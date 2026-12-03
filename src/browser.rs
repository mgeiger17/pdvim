use anyhow::{Context, Result};
use std::{path::Path, sync::mpsc};

fn document_url(path: &Path) -> Result<url::Url> {
    let path = path.canonicalize().context("Cannot locate PDF")?;
    url::Url::from_file_path(path).map_err(|_| anyhow::anyhow!("Cannot create PDF file URL"))
}

pub fn open(
    path: &Path,
    ctx: eframe::egui::Context,
) -> Result<mpsc::Receiver<std::io::Result<()>>> {
    let url = document_url(path)?;
    let (sender, receiver) = mpsc::channel();
    // Browser discovery may invoke desktop utilities; keep it off the UI thread.
    std::thread::Builder::new()
        .name("pdvim-browser".into())
        .spawn(move || {
            let _ = sender.send(webbrowser::open(url.as_str()));
            ctx.request_repaint();
        })
        .context("Cannot start browser launcher")?;
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_url_preserves_special_characters_without_query_or_fragment() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("paper #1 ? 100% & notes.pdf");
        let url = document_url(&path).unwrap();
        assert_eq!(url.scheme(), "file");
        assert_eq!(url.to_file_path().unwrap(), path.canonicalize().unwrap());
        assert!(url.query().is_none());
        assert!(url.fragment().is_none());
        assert!(url.as_str().contains("%23"));
        assert!(url.as_str().contains("%3F"));
        assert!(url.as_str().contains("%25"));
    }

    #[test]
    fn missing_file_returns_an_error_before_launch() {
        let dir = crate::test_support::TestDir::new();
        assert!(open(&dir.0.join("missing.pdf"), eframe::egui::Context::default()).is_err());
    }
}
