use anyhow::{Context, Result};
use std::{
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
};

fn command(path: &Path, macos: bool) -> Command {
    let mut command = Command::new(if macos { "open" } else { "xdg-open" });
    if macos {
        command.args(["-t", "--"]);
    }
    command.arg(path);
    command
}

pub fn open(
    path: &Path,
    ctx: eframe::egui::Context,
) -> Result<mpsc::Receiver<std::io::Result<()>>> {
    let path = path
        .canonicalize()
        .context("Cannot locate configuration file")?;
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("pdvim-editor".into())
        .spawn(move || {
            let result = command(&path, cfg!(target_os = "macos"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .output()
                .and_then(|output| {
                    if output.status.success() {
                        Ok(())
                    } else {
                        Err(std::io::Error::other(format!(
                            "Editor launcher exited with {}: {}",
                            output.status,
                            String::from_utf8_lossy(&output.stderr).trim()
                        )))
                    }
                });
            let _ = sender.send(result);
            ctx.request_repaint();
        })
        .context("Cannot start editor launcher")?;
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_paths_are_literal_arguments_on_both_platforms() {
        let path = Path::new("/tmp/config #1 $(command) & settings.toml");
        for macos in [true, false] {
            let command = command(path, macos);
            assert_eq!(
                command.get_program(),
                if macos { "open" } else { "xdg-open" }
            );
            let args = command.get_args().collect::<Vec<_>>();
            assert_eq!(args.last().copied(), Some(path.as_os_str()));
            assert_eq!(args.len(), if macos { 3 } else { 1 });
        }
    }

    #[test]
    fn missing_config_does_not_start_an_external_program() {
        let dir = crate::test_support::TestDir::new();
        assert!(
            open(
                &dir.0.join("missing.toml"),
                eframe::egui::Context::default()
            )
            .is_err()
        );
    }
}
