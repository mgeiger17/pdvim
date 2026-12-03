use super::{Files, is_pdf};
use crate::config::home;
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) struct Batch {
    pub paths: Vec<PathBuf>,
    pub done: bool,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub directory: Option<PathBuf>,
}

pub(super) struct Scan {
    pub receiver: Receiver<Batch>,
    cancel: Arc<AtomicBool>,
}

struct Policy {
    root: PathBuf,
    included: Vec<PathBuf>,
    excluded: Vec<PathBuf>,
    config: Files,
    excluded_home_dirs: Vec<PathBuf>,
    macos: bool,
    errors: Vec<String>,
    skipped: usize,
}

impl Policy {
    fn new(config: Files, home: &Path, macos: bool) -> Self {
        let mut names = vec!["Music", "Movies", "Pictures", "Videos", "Photos"];
        if macos {
            names.extend(["Library", "Desktop", "Documents", "Downloads"]);
        }
        let root = absolute(&resolve(&config.search_root, home, home));
        let mut errors = Vec::new();
        let mut skipped = 0;
        let included = config
            .include_paths
            .iter()
            .flat_map(|path| {
                let path = resolve(path, home, &root);
                // Literal includes need no filesystem probe; glob expansion only opens
                // the explicitly named parent (e.g. Library/CloudStorage, not Library).
                if !path.to_string_lossy().contains(['*', '?', '[']) {
                    return vec![absolute(&path)];
                }
                glob::glob(&path.to_string_lossy())
                    .into_iter()
                    .flatten()
                    .filter_map(|result| match result {
                        Ok(path) => Some(path),
                        Err(error) => {
                            record_error(error.path(), error.error(), &mut skipped, &mut errors);
                            None
                        }
                    })
                    .map(|p| absolute(&p))
                    .collect()
            })
            .collect();
        let excluded = config
            .exclude_paths
            .iter()
            .map(|p| absolute(&resolve(p, home, &root)))
            .collect();
        Self {
            root,
            included,
            excluded,
            excluded_home_dirs: if config.skip_sensitive_dirs {
                names
                    .into_iter()
                    .map(|name| absolute(&home.join(name)))
                    .collect()
            } else {
                vec![]
            },
            config,
            macos,
            errors,
            skipped,
        }
    }

    fn skip_directory(&self, path: &Path) -> bool {
        if self.is_included(path) {
            return false;
        }
        self.sensitive_path(path)
            || self
                .excluded
                .iter()
                .any(|excluded| self.starts_with(path, excluded))
            || self.config.exclude_dirs.iter().any(|excluded| {
                !excluded.is_empty()
                    && (path
                        .file_name()
                        .is_some_and(|name| name == excluded.as_str())
                        || path
                            .strip_prefix(&self.root)
                            .is_ok_and(|relative| relative.starts_with(excluded)))
            })
    }

    fn sensitive_path(&self, path: &Path) -> bool {
        self.excluded_home_dirs
            .iter()
            .any(|excluded| self.starts_with(path, excluded))
    }

    fn is_included(&self, path: &Path) -> bool {
        self.included
            .iter()
            .any(|included| self.starts_with(path, included))
    }

    fn starts_with(&self, path: &Path, prefix: &Path) -> bool {
        if !self.macos {
            return path.starts_with(prefix);
        }
        let mut components = path.components();
        prefix.components().all(|part| {
            components.next().is_some_and(|actual| {
                actual
                    .as_os_str()
                    .as_encoded_bytes()
                    .eq_ignore_ascii_case(part.as_os_str().as_encoded_bytes())
            })
        })
    }
}

fn record_error(
    path: &Path,
    error: &std::io::Error,
    skipped: &mut usize,
    errors: &mut Vec<String>,
) {
    *skipped += 1;
    if errors.len() < 16 {
        errors.push(format!("{}: {error}", path.display()));
    }
}

fn resolve(path: &str, home: &Path, root: &Path) -> PathBuf {
    if path == "~" {
        home.to_path_buf()
    } else if let Some(tail) = path.strip_prefix("~/") {
        home.join(tail)
    } else {
        root.join(path)
    }
}

// Normalize without resolving symlinks or accessing potentially protected paths.
fn absolute(path: &Path) -> PathBuf {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        let Ok(current) = std::env::current_dir() else {
            return path.to_path_buf();
        };
        current.join(path)
    };
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

impl Scan {
    pub fn start(config: Files, ctx: eframe::egui::Context) -> Self {
        // Resolve globs on the scan thread, never on the UI thread.
        Self::spawn(
            move || Policy::new(config, &home(), cfg!(target_os = "macos")),
            ctx,
        )
    }

    #[cfg(test)]
    fn with_policy(policy: Policy, ctx: eframe::egui::Context) -> Self {
        Self::spawn(move || policy, ctx)
    }

    fn spawn(policy: impl FnOnce() -> Policy + Send + 'static, ctx: eframe::egui::Context) -> Self {
        let (sender, receiver) = mpsc::sync_channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        thread::spawn(move || {
            let policy = policy();
            let mut paths = Vec::new();
            let mut skipped = policy.skipped;
            let mut errors = policy.errors.clone();
            let mut last_batch = Instant::now();
            // Breadth-first traversal yields document folders before deep tool
            // environments can monopolize discovery. Includes are visited first.
            let mut directories = VecDeque::from(policy.included.clone());
            directories.push_back(policy.root.clone());
            let mut visited = HashSet::new();
            let mut found = HashSet::new();
            while let Some(directory) = directories.pop_front() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // Check exclusions BEFORE metadata/read_dir: opening a directory
                // first can already trigger a macOS privacy permission dialog.
                if !visited.insert(directory.clone()) || policy.skip_directory(&directory) {
                    continue;
                }
                if last_batch.elapsed() >= Duration::from_millis(100) {
                    if sender
                        .send(Batch {
                            paths: std::mem::take(&mut paths),
                            done: false,
                            skipped,
                            errors: errors.clone(),
                            directory: Some(directory.clone()),
                        })
                        .is_err()
                    {
                        return;
                    }
                    ctx.request_repaint();
                    last_batch = Instant::now();
                }
                match fs::symlink_metadata(&directory) {
                    Ok(metadata) if metadata.is_dir() => {}
                    Ok(metadata) if metadata.is_file() && is_pdf(&directory) => {
                        if found.insert(directory.clone()) {
                            paths.push(directory);
                        }
                        continue;
                    }
                    Ok(_) => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => {
                        record_error(&directory, &error, &mut skipped, &mut errors);
                        continue;
                    }
                }
                let entries = match fs::read_dir(&directory) {
                    Ok(entries) => entries,
                    Err(error) => {
                        record_error(&directory, &error, &mut skipped, &mut errors);
                        continue;
                    }
                };
                for entry in entries {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            record_error(&directory, &error, &mut skipped, &mut errors);
                            continue;
                        }
                    };
                    let path = entry.path();
                    if !policy.is_included(&path)
                        && !policy.config.include_hidden
                        && entry.file_name().to_string_lossy().starts_with('.')
                    {
                        continue;
                    }
                    if policy.skip_directory(&path) {
                        continue;
                    }
                    match entry.file_type() {
                        Ok(kind) if kind.is_dir() => directories.push_back(path),
                        Ok(kind)
                            if kind.is_file() && is_pdf(&path) && found.insert(path.clone()) =>
                        {
                            paths.push(path)
                        }
                        Err(error) => record_error(&path, &error, &mut skipped, &mut errors),
                        _ => {}
                    }
                    if paths.len() >= 128
                        || (!paths.is_empty() && last_batch.elapsed() >= Duration::from_millis(100))
                    {
                        if sender
                            .send(Batch {
                                paths: std::mem::take(&mut paths),
                                done: false,
                                skipped,
                                errors: errors.clone(),
                                directory: Some(directory.clone()),
                            })
                            .is_err()
                        {
                            return;
                        }
                        ctx.request_repaint();
                        last_batch = Instant::now();
                    }
                }
            }
            let _ = sender.send(Batch {
                paths,
                done: true,
                skipped,
                errors,
                directory: None,
            });
            ctx.request_repaint();
        });
        Self { receiver, cancel }
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Config, DEFAULT_CONFIG},
        test_support::TestDir,
    };

    fn config(root: &Path) -> Files {
        let mut config = toml::from_str::<Config>(DEFAULT_CONFIG).unwrap().files;
        config.search_root = root.display().to_string();
        config.include_paths.clear();
        config
    }

    fn collect(policy: Policy) -> (Vec<PathBuf>, usize) {
        let scan = Scan::with_policy(policy, eframe::egui::Context::default());
        let mut paths = Vec::new();
        loop {
            let batch = scan.receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            paths.extend(batch.paths);
            if batch.done {
                paths.sort();
                return (paths, batch.skipped);
            }
        }
    }

    fn pdf(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"fixture").unwrap();
        path
    }

    #[test]
    fn breadth_first_scan_finds_shallow_documents_before_deep_environments() {
        let dir = TestDir::new();
        let shallow = pdf(&dir.0, "papers/important.pdf");
        let deep = pdf(&dir.0, "tools/environment/packages/vendor/assets/icon.pdf");
        let scan = Scan::with_policy(
            Policy::new(config(&dir.0), &dir.0, false),
            eframe::egui::Context::default(),
        );
        let mut paths = Vec::new();
        loop {
            let batch = scan.receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            paths.extend(batch.paths);
            if batch.done {
                break;
            }
        }
        assert_eq!(paths, [shallow, deep]);
    }

    #[test]
    fn diagnostic_samples_are_bounded_and_include_the_failed_path() {
        let mut skipped = 0;
        let mut errors = Vec::new();
        for i in 0..30 {
            record_error(
                Path::new(&format!("/cloud/folder-{i}")),
                &std::io::Error::from(std::io::ErrorKind::PermissionDenied),
                &mut skipped,
                &mut errors,
            );
        }
        assert_eq!(skipped, 30);
        assert_eq!(errors.len(), 16);
        assert!(errors[0].contains("/cloud/folder-0"));
        assert!(errors[0].contains("permission denied"));
    }

    #[test]
    fn default_includes_find_downloads_and_onedrive_without_opening_other_library_folders() {
        let dir = TestDir::new();
        let downloads = pdf(&dir.0, "Downloads/paper.pdf");
        let cloud = pdf(&dir.0, "Library/CloudStorage/OneDrive-Work/report.pdf");
        let legacy = pdf(&dir.0, "OneDrive Personal/notes.pdf");
        pdf(&dir.0, "Library/CloudStorage/OtherCloud/private.pdf");
        pdf(&dir.0, "Library/private.pdf");
        pdf(&dir.0, "Music/private.pdf");
        let defaults: Config = toml::from_str(DEFAULT_CONFIG).unwrap();
        let (paths, skipped) = collect(Policy::new(defaults.files, &dir.0, true));
        let mut expected = vec![downloads, cloud, legacy];
        expected.sort();
        assert_eq!(paths, expected);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn includes_override_parent_and_child_exclusions_and_hidden_rules_without_duplicates() {
        let dir = TestDir::new();
        let kept = pdf(&dir.0, "blocked/keep/.hidden/target/paper.pdf");
        let single = pdf(&dir.0, "blocked/single.pdf");
        pdf(&dir.0, "blocked/private.pdf");
        let mut config = config(&dir.0);
        config.exclude_paths = vec!["blocked".into(), "blocked/keep/.hidden".into()];
        config.include_paths = vec![
            "blocked/keep".into(),
            "blocked/keep/.hidden".into(),
            "blocked/single.pdf".into(),
        ];
        let (paths, skipped) = collect(Policy::new(config, &dir.0, false));
        assert_eq!(paths, vec![kept, single]);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn absolute_includes_outside_search_root_override_sensitive_paths() {
        let dir = TestDir::new();
        let wanted = pdf(&dir.0, "Music/scores/paper.pdf");
        pdf(&dir.0, "Music/private.pdf");
        let mut config = config(&dir.0.join("projects"));
        config.include_paths = vec![dir.0.join("Music/scores").display().to_string()];
        config.exclude_paths = vec![dir.0.join("Music").display().to_string()];
        let (paths, _) = collect(Policy::new(config, &dir.0, true));
        assert_eq!(paths, vec![wanted]);
    }

    #[test]
    fn macos_home_scan_excludes_media_and_privacy_directories() {
        let dir = TestDir::new();
        for name in [
            "Music",
            "Movies",
            "Pictures",
            "Videos",
            "Photos",
            "Library",
            "Desktop",
            "Documents",
            "Downloads",
        ] {
            pdf(&dir.0, &format!("{name}/private.pdf"));
        }
        let wanted = pdf(&dir.0, "projects/paper.pdf");
        let nested = pdf(&dir.0, "projects/Library/reference.pdf");
        let (paths, skipped) = collect(Policy::new(config(&dir.0), &dir.0, true));
        let mut expected = vec![wanted, nested];
        expected.sort();
        assert_eq!(paths, expected);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn sensitive_roots_are_rejected_before_any_filesystem_access() {
        let dir = TestDir::new();
        // These paths do not exist. Attempting metadata/read_dir would report an error.
        for path in [
            "Music",
            "music",
            "Library/CloudStorage",
            "projects/../Documents",
        ] {
            let (paths, skipped) = collect(Policy::new(config(&dir.0.join(path)), &dir.0, true));
            assert!(paths.is_empty());
            assert_eq!(skipped, 0);
        }
    }

    #[test]
    fn linux_keeps_document_folders_and_sensitive_filter_can_be_disabled() {
        let dir = TestDir::new();
        let document = pdf(&dir.0, "Documents/paper.pdf");
        let media = pdf(&dir.0, "Music/score.pdf");
        let (paths, _) = collect(Policy::new(config(&dir.0), &dir.0, false));
        assert_eq!(paths, std::slice::from_ref(&document));
        let mut config = config(&dir.0);
        config.skip_sensitive_dirs = false;
        let (paths, _) = collect(Policy::new(config, &dir.0, true));
        assert_eq!(paths, [document, media]);
    }

    #[test]
    fn explicit_exclusions_apply_to_the_root_before_opening_it() {
        let dir = TestDir::new();
        let mut config = config(&dir.0.join("blocked"));
        config.exclude_dirs = vec!["blocked".into()];
        let (paths, skipped) = collect(Policy::new(config, &dir.0, false));
        assert!(paths.is_empty());
        assert_eq!(skipped, 0);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed_even_as_the_search_root() {
        use std::os::unix::fs::symlink;
        let dir = TestDir::new();
        pdf(&dir.0, "Music/score.pdf");
        fs::create_dir(dir.0.join("projects")).unwrap();
        let link = dir.0.join("projects/alias");
        symlink(dir.0.join("Music"), &link).unwrap();
        for root in [&dir.0, &link] {
            let (paths, skipped) = collect(Policy::new(config(root), &dir.0, false));
            assert!(paths.is_empty());
            assert_eq!(skipped, 0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn permission_denied_does_not_stop_other_results() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        let wanted = pdf(&dir.0, "projects/paper.pdf");
        pdf(&dir.0, "locked/secret.pdf");
        let locked = dir.0.join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).unwrap();
        let denied = fs::read_dir(&locked).is_err();
        let result = collect(Policy::new(config(&dir.0), &dir.0, false));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        // Privileged test runners may still read a mode-000 directory.
        if denied {
            assert_eq!(result, (vec![wanted], 1));
        } else {
            assert!(result.0.contains(&wanted));
        }
    }
}
