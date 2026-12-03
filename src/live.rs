use crate::config::LiveReload;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    Some(Stamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        #[cfg(unix)]
        identity: {
            use std::os::unix::fs::MetadataExt;
            (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            )
        },
    })
}

struct Changes {
    observed: Option<Stamp>,
    changed_at: Option<Instant>,
    debounce: Duration,
}

impl Changes {
    fn sample(&mut self, stamp: Option<Stamp>, now: Instant) -> bool {
        if stamp != self.observed {
            self.observed = stamp;
            self.changed_at = Some(now);
        }
        if self
            .changed_at
            .is_some_and(|at| now.duration_since(at) >= self.debounce)
        {
            self.changed_at = None;
            return true;
        }
        false
    }
}

pub(crate) struct FileWatch {
    changed: Receiver<()>,
    stop: Sender<()>,
}

impl FileWatch {
    pub fn start(
        path: PathBuf,
        config: &LiveReload,
        ctx: eframe::egui::Context,
    ) -> std::io::Result<Self> {
        let (stop, stopped) = mpsc::channel();
        let (notify, changed) = mpsc::sync_channel(1);
        let interval = Duration::from_millis(config.poll_interval_ms);
        let mut changes = Changes {
            observed: stamp(&path),
            changed_at: None,
            debounce: Duration::from_millis(config.debounce_ms),
        };
        std::thread::Builder::new()
            .name("pdvim-file-watch".into())
            .spawn(move || {
                while matches!(
                    stopped.recv_timeout(interval),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    // Metadata only: no document reads or hashes while the file is unchanged.
                    if changes.sample(stamp(&path), Instant::now()) {
                        match notify.try_send(()) {
                            Ok(()) => ctx.request_repaint(),
                            Err(mpsc::TrySendError::Full(())) => {}
                            Err(mpsc::TrySendError::Disconnected(())) => break,
                        }
                    }
                }
            })?;
        Ok(Self { changed, stop })
    }

    pub fn changed(&self) -> bool {
        self.changed.try_recv().is_ok()
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_files_are_idle_and_write_bursts_are_debounced() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("watched.pdf");
        let original = stamp(&path);
        let now = Instant::now();
        let mut changes = Changes {
            observed: original.clone(),
            changed_at: None,
            debounce: Duration::from_millis(300),
        };
        assert!(!changes.sample(original.clone(), now));
        assert!(!changes.sample(original.clone(), now + Duration::from_secs(5)));
        assert!(!changes.sample(None, now + Duration::from_secs(6)));
        assert!(!changes.sample(original.clone(), now + Duration::from_millis(6200)));
        assert!(!changes.sample(original.clone(), now + Duration::from_millis(6400)));
        assert!(changes.sample(original.clone(), now + Duration::from_millis(6500)));
        assert!(!changes.sample(original, now + Duration::from_secs(9)));
    }

    #[test]
    fn watcher_detects_atomic_replacement_and_recreation() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("watched.pdf");
        let watch = FileWatch::start(
            path.clone(),
            &LiveReload {
                enabled: true,
                poll_interval_ms: 20,
                debounce_ms: 20,
            },
            eframe::egui::Context::default(),
        )
        .unwrap();
        let before = stamp(&path);
        let replacement = dir.pdf("replacement.pdf");
        std::fs::rename(replacement, &path).unwrap();
        assert_ne!(before, stamp(&path));
        watch.changed.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::remove_file(&path).unwrap();
        watch.changed.recv_timeout(Duration::from_secs(5)).unwrap();
        dir.pdf("watched.pdf");
        watch.changed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!watch.changed());
        let FileWatch { ref stop, .. } = watch;
        stop.send(()).unwrap();
        assert!(matches!(
            watch.changed.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }
}
