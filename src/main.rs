use anyhow::{Result, bail};
#[cfg(not(target_os = "macos"))]
use pdvim::app::Pdvim;
use pdvim::{app::Launch, config, pdf};
use std::path::PathBuf;

#[cfg(target_os = "macos")]
mod macos;

fn main() {
    if let Err(error) = run() {
        eprintln!("pdvim: {error:#}");
        std::process::exit(1);
    }
}
fn run() -> Result<()> {
    let mut launch = Launch {
        config: config::config_path(),
        data: config::data_dir(),
        pdfium: None,
        file: None,
        find: false,
        screenshot: None,
    };
    let mut check = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") => {
                launch.config = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| anyhow::anyhow!("--config needs a path"))?
            }
            Some("--data-dir") => {
                launch.data = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| anyhow::anyhow!("--data-dir needs a path"))?
            }
            Some("--pdfium") => {
                launch.pdfium = Some(
                    args.next()
                        .map(PathBuf::from)
                        .ok_or_else(|| anyhow::anyhow!("--pdfium needs the library path"))?,
                )
            }
            Some("--screenshot") => {
                launch.screenshot = Some(
                    args.next()
                        .map(PathBuf::from)
                        .ok_or_else(|| anyhow::anyhow!("--screenshot needs a PNG path"))?,
                )
            }
            Some("--find") => launch.find = true,
            Some("--check") => check = true,
            Some("--version" | "-V") => {
                println!("pdvim {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("--help" | "-h") => {
                println!(
                    "pdvim - keyboard-first PDF reader\n\nUsage: pdvim [OPTIONS] [PDF]\n\n  --config PATH       TOML configuration\n  --data-dir PATH     History and global marks\n  --pdfium PATH       PDFium shared library\n  --find              Open PDF finder on launch\n  --check             Check PDF engine and optional PDF without a window\n  --screenshot PATH   Save one rendered frame to PNG and exit\n  --version           Print the pdvim version\n  --help              Print this help"
                );
                return Ok(());
            }
            Some(s) if s.starts_with('-') => bail!("Unknown option: {s}"),
            _ => {
                if launch.file.is_some() {
                    bail!("Only one PDF per window is supported");
                }
                launch.file = Some(arg.into());
            }
        }
    }
    let config = config::Config::load(&launch.config)?;
    if check {
        return pdf::check(launch.pdfium.as_deref(), launch.file.as_deref());
    }
    let store = pdvim::state::Store::open(&launch.data)?;
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Pdvim")
            .with_inner_size([1100.0, 850.0])
            .with_min_inner_size([420.0, 320.0]),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    return macos::run(native, config, store, launch);

    #[cfg(not(target_os = "macos"))]
    eframe::run_native(
        "Pdvim",
        native,
        Box::new(move |cc| Ok(Box::new(Pdvim::new(cc, config, store, launch)))),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}
