use super::{Files, is_pdf};
use crate::config::{expand_home, home};
use std::{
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
}

pub(super) struct Scan {
    pub receiver: Receiver<Batch>,
    cancel: Arc<AtomicBool>,
}

struct Policy {
    root: PathBuf,
    config: Files,
    excluded_home_dirs: Vec<PathBuf>,
    macos: bool,
}

impl Policy {
    fn new(config: Files, home: &Path, macos: bool) -> Self {
        let mut names = vec!["Music", "Movies", "Pictures", "Videos", "Photos"];
        if macos {
            names.extend(["Library", "Desktop", "Documents", "Downloads"]);
        }
        Self {
            root: absolute(&expand_home(&config.search_root)),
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
        }
    }

    fn skip_directory(&self, path: &Path) -> bool {
        self.sensitive_path(path)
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
        self.excluded_home_dirs.iter().any(|excluded| {
            if !self.macos {
                return path.starts_with(excluded);
            }
            let mut components = path.components();
            excluded.components().all(|part| {
                components.next().is_some_and(|actual| {
                    actual
                        .as_os_str()
                        .as_encoded_bytes()
                        .eq_ignore_ascii_case(part.as_os_str().as_encoded_bytes())
                })
            })
        })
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
        Self::with_policy(Policy::new(config, &home(), cfg!(target_os = "macos")), ctx)
    }

    fn with_policy(policy: Policy, ctx: eframe::egui::Context) -> Self {
        let (sender, receiver) = mpsc::sync_channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        thread::spawn(move || {
            let mut paths = Vec::new();
            let mut skipped = 0;
            let mut last_batch = Instant::now();
            let mut directories = vec![policy.root.clone()];
            while let Some(directory) = directories.pop() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // Check exclusions BEFORE metadata/read_dir: opening a directory
                // first can already trigger a macOS privacy permission dialog.
                if policy.skip_directory(&directory) {
                    continue;
                }
                match fs::symlink_metadata(&directory) {
                    Ok(metadata) if metadata.is_dir() => {}
                    Ok(_) => continue,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
                let entries = match fs::read_dir(&directory) {
                    Ok(entries) => entries,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                };
                for entry in entries {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(_) => {
                            skipped += 1;
                            continue;
                        }
                    };
                    if !policy.config.include_hidden
                        && entry.file_name().to_string_lossy().starts_with('.')
                    {
                        continue;
                    }
                    let path = entry.path();
                    if policy.sensitive_path(&path) {
                        continue;
                    }
                    match entry.file_type() {
                        Ok(kind) if kind.is_dir() => {
                            if !policy.skip_directory(&path) {
                                directories.push(path);
                            }
                        }
                        Ok(kind) if kind.is_file() && is_pdf(&path) => paths.push(path),
                        Err(_) => skipped += 1,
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
