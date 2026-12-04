use crate::geometry::PageSize;
use anyhow::{Context, Result, bail};
use eframe::egui::{self, Pos2, Rect, pos2};
use pdfium_render::prelude::*;
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

#[derive(Clone, Debug)]
pub struct TocEntry {
    pub title: String,
    pub page: usize,
    pub fraction: f32,
    pub depth: usize,
}
#[derive(Clone, Debug)]
pub struct Glyph {
    pub text: String,
    pub rect: Rect,
}
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub rect: Rect,
    pub page: usize,
    pub position: Option<Pos2>,
}
#[derive(Clone, Debug)]
pub struct Match {
    pub page: usize,
    pub rects: Vec<Rect>,
}
pub struct Metadata {
    pub sizes: Vec<PageSize>,
    pub toc: Vec<TocEntry>,
}
#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub struct RenderKey {
    pub document: u64,
    pub page: usize,
    pub width: i32,
    pub height: i32,
}

pub enum Request {
    Open {
        id: u64,
        path: PathBuf,
    },
    Reload {
        id: u64,
        next_id: u64,
        path: PathBuf,
    },
    Render(RenderKey),
    Text {
        id: u64,
        page: usize,
    },
    Links {
        id: u64,
        page: usize,
    },
    Search {
        id: u64,
        serial: u64,
        query: String,
    },
}
pub enum Response {
    Links {
        id: u64,
        page: usize,
        links: Vec<Link>,
    },
    RenderSkipped(RenderKey),
    Reloaded {
        id: u64,
        next_id: u64,
        metadata: Metadata,
    },
    ReloadFailed {
        id: u64,
        next_id: u64,
        message: String,
    },
    Opened {
        id: u64,
        metadata: Metadata,
    },
    Image {
        key: RenderKey,
        image: egui::ColorImage,
    },
    Text {
        id: u64,
        page: usize,
        glyphs: Vec<Glyph>,
    },
    Matches {
        id: u64,
        serial: u64,
        matches: Vec<Match>,
        done: bool,
    },
    Error {
        id: u64,
        message: String,
        render: Option<RenderKey>,
    },
}
pub struct Worker {
    pub sender: Sender<Request>,
    pub receiver: Receiver<Response>,
    pub document: Arc<AtomicU64>,
    pub search: Arc<AtomicU64>,
    render_targets: Arc<Mutex<Option<HashSet<RenderKey>>>>,
}

pub fn bind(path: Option<&Path>) -> Result<Pdfium> {
    let mut paths = Vec::new();
    if let Some(p) = path {
        if !p.is_file() {
            bail!("PDFium library does not exist: {}", p.display());
        }
        paths.push(p.to_path_buf());
    }
    if let Some(p) = std::env::var_os("PDVIM_PDFIUM") {
        paths.push(PathBuf::from(p));
    }
    let name = if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(dir.join(name));
        paths.push(dir.join("../Frameworks").join(name));
    }
    paths.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("vendor/pdfium/lib")
            .join(name),
    );
    for path in paths {
        if path.exists() {
            return initialized_pdfium(Pdfium::bind_to_library(&path))
                .with_context(|| format!("Cannot load PDFium from {}", path.display()));
        }
    }
    initialized_pdfium(Pdfium::bind_to_system_library()).context("PDFium is missing. Run sh scripts/fetch-pdfium.sh or set PDVIM_PDFIUM to the shared library path")
}

fn initialized_pdfium(
    bindings: std::result::Result<Box<dyn PdfiumLibraryBindings>, PdfiumError>,
) -> Result<Pdfium> {
    match bindings {
        Ok(bindings) => Ok(Pdfium::new(bindings)),
        // pdfium-render owns a process-wide OnceLock. Default reuses that binding
        // without initializing PDFium a second time.
        Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => Ok(Pdfium::default()),
        Err(error) => Err(error.into()),
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.document.fetch_add(1, Ordering::Relaxed);
        self.search.fetch_add(1, Ordering::Relaxed);
    }
}

impl Worker {
    pub fn set_render_targets(&self, keys: impl Iterator<Item = RenderKey>) {
        *self.render_targets.lock().unwrap() = Some(keys.collect());
    }

    pub fn start(path: Option<PathBuf>, ctx: egui::Context, lcd_text: bool) -> Self {
        let (sender, requests) = mpsc::channel();
        let (responses, receiver) = mpsc::channel();
        let document = Arc::new(AtomicU64::new(0));
        let search = Arc::new(AtomicU64::new(0));
        let doc_epoch = document.clone();
        let search_epoch = search.clone();
        let render_targets: Arc<Mutex<Option<HashSet<RenderKey>>>> = Arc::default();
        let targets = render_targets.clone();
        thread::spawn(move || {
            let wanted = |key: &RenderKey| {
                targets
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_none_or(|keys| keys.contains(key))
            };
            let send = |response| {
                let _ = responses.send(response);
                ctx.request_repaint();
            };
            let pdfium = match bind(path.as_deref()) {
                Ok(p) => p,
                Err(e) => {
                    send(Response::Error {
                        id: 0,
                        message: format!("{e:#}"),
                        render: None,
                    });
                    return;
                }
            };
            let mut doc = None;
            let mut current = 0;
            let mut search_job: Option<(u64, String, usize)> = None;
            let mut queue = VecDeque::new();
            loop {
                queue.extend(requests.try_iter());
                let request = if let Some(r) = queue.pop_front() {
                    Some(r)
                } else if search_job.is_some() {
                    None
                } else {
                    match requests.recv() {
                        Ok(r) => Some(r),
                        Err(_) => break,
                    }
                };
                if let Some(request) = request {
                    match request {
                        Request::Open { id, path } => {
                            if id != doc_epoch.load(Ordering::Relaxed) {
                                continue;
                            }
                            search_job = None;
                            doc = None;
                            current = id;
                            match load_snapshot(&pdfium, &path) {
                                Ok(opened) => match metadata(&opened) {
                                    Ok(metadata) => {
                                        doc = Some(opened);
                                        send(Response::Opened { id, metadata });
                                    }
                                    Err(e) => send(Response::Error {
                                        id,
                                        message: format!("{e:#}"),
                                        render: None,
                                    }),
                                },
                                Err(e) => send(Response::Error {
                                    id,
                                    message: format!(
                                        "Cannot open {}: {e}. Encrypted PDFs require an unencrypted copy.",
                                        path.display()
                                    ),
                                    render: None,
                                }),
                            }
                        }
                        Request::Reload { id, next_id, path } => {
                            if id != current || id != doc_epoch.load(Ordering::Relaxed) {
                                continue;
                            }
                            let result = load_snapshot(&pdfium, &path).and_then(|opened| {
                                let metadata = metadata(&opened)?;
                                Ok((opened, metadata))
                            });
                            match result {
                                Ok((opened, metadata)) => {
                                    // Do not overwrite a newer Open request while a reload was parsing.
                                    if doc_epoch
                                        .compare_exchange(
                                            id,
                                            next_id,
                                            Ordering::Relaxed,
                                            Ordering::Relaxed,
                                        )
                                        .is_err()
                                    {
                                        continue;
                                    }
                                    doc = Some(opened);
                                    current = next_id;
                                    search_job = None;
                                    send(Response::Reloaded {
                                        id,
                                        next_id,
                                        metadata,
                                    });
                                }
                                Err(error) => send(Response::ReloadFailed {
                                    id,
                                    next_id,
                                    message: format!("{error:#}"),
                                }),
                            }
                        }
                        Request::Render(key) => {
                            if key.document != current
                                || current != doc_epoch.load(Ordering::Relaxed)
                            {
                                continue;
                            }
                            if !wanted(&key) {
                                send(Response::RenderSkipped(key));
                                continue;
                            }
                            if let Some(doc) = &doc {
                                let result = (|| -> Result<_> {
                                    let page = doc.pages().get(key.page as i32)?;
                                    let bitmap = page.render_with_config(
                                        &PdfRenderConfig::new()
                                            .set_target_size(key.width, key.height)
                                            .use_lcd_text_rendering(lcd_text)
                                            .render_form_data(true),
                                    )?;
                                    Ok((
                                        [bitmap.width() as usize, bitmap.height() as usize],
                                        bitmap.as_rgba_bytes(),
                                    ))
                                })();
                                if !wanted(&key) {
                                    send(Response::RenderSkipped(key));
                                    continue;
                                }
                                match result {
                                    Ok((size, rgba)) => {
                                        let image =
                                            egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
                                        if wanted(&key) {
                                            send(Response::Image { key, image });
                                        } else {
                                            send(Response::RenderSkipped(key));
                                        }
                                    }
                                    Err(e) => send(Response::Error {
                                        id: current,
                                        message: format!("Page {}: {e}", key.page + 1),
                                        render: Some(key),
                                    }),
                                }
                            }
                        }
                        Request::Text { id, page } => {
                            if id != current || current != doc_epoch.load(Ordering::Relaxed) {
                                continue;
                            }
                            if let Some(doc) = &doc {
                                match glyphs(doc, page) {
                                    Ok(glyphs) => send(Response::Text { id, page, glyphs }),
                                    Err(e) => send(Response::Error {
                                        id,
                                        message: format!("Text on page {}: {e}", page + 1),
                                        render: None,
                                    }),
                                }
                            }
                        }
                        Request::Links { id, page } => {
                            if id != current || current != doc_epoch.load(Ordering::Relaxed) {
                                continue;
                            }
                            if let Some(doc) = &doc {
                                let links = match links(doc, page) {
                                    Ok(links) => links,
                                    Err(error) => {
                                        send(Response::Error {
                                            id,
                                            message: format!("Links on page {}: {error}", page + 1),
                                            render: None,
                                        });
                                        vec![]
                                    }
                                };
                                send(Response::Links { id, page, links });
                            }
                        }
                        Request::Search { id, serial, query } => {
                            if id == current && serial == search_epoch.load(Ordering::Relaxed) {
                                search_job = Some((serial, query, 0));
                            }
                        }
                    }
                } else if let (Some((serial, query, page)), Some(doc)) = (&mut search_job, &doc) {
                    if *serial != search_epoch.load(Ordering::Relaxed)
                        || current != doc_epoch.load(Ordering::Relaxed)
                    {
                        search_job = None;
                        continue;
                    }
                    let result = search_page(doc, *page, query);
                    let done = *page + 1 >= doc.pages().len() as usize;
                    match result {
                        Ok(matches) => send(Response::Matches {
                            id: current,
                            serial: *serial,
                            matches,
                            done,
                        }),
                        Err(e) => {
                            send(Response::Error {
                                id: current,
                                message: format!("Search: {e}"),
                                render: None,
                            });
                            send(Response::Matches {
                                id: current,
                                serial: *serial,
                                matches: vec![],
                                done: true,
                            });
                            search_job = None;
                            continue;
                        }
                    }
                    *page += 1;
                    if done {
                        search_job = None;
                    }
                }
            }
        });
        Self {
            sender,
            receiver,
            document,
            search,
            render_targets,
        }
    }
}

fn load_snapshot<'a>(pdfium: &'a Pdfium, path: &Path) -> Result<PdfDocument<'a>> {
    let timer = crate::diagnostics::LoadTimer::new("snapshot");
    let before = crate::live::stamp(path);
    let bytes = std::fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
    timer.mark("file read");
    if before.is_none() || before != crate::live::stamp(path) {
        bail!("PDF changed while being read");
    }
    // PDFium reads lazily. Owned bytes keep the current version valid even if
    // an editor truncates or replaces the source file during rendering.
    let document = pdfium
        .load_pdf_from_byte_vec(bytes, None)
        .context("Cannot parse PDF snapshot")?;
    timer.mark("snapshot parsed");
    Ok(document)
}

pub fn metadata(doc: &PdfDocument<'_>) -> Result<Metadata> {
    let timer = crate::diagnostics::LoadTimer::new("metadata");
    // Read dimensions without parsing content streams on every page.
    let sizes = doc
        .pages()
        .page_sizes()?
        .into_iter()
        .map(|size| PageSize {
            width: size.width().value,
            height: size.height().value,
        })
        .collect::<Vec<_>>();
    if sizes.is_empty() {
        bail!("PDF has no pages");
    }
    if sizes
        .iter()
        .any(|s| !s.width.is_finite() || !s.height.is_finite() || s.width <= 0.0 || s.height <= 0.0)
    {
        bail!("PDF has invalid page dimensions");
    }
    let mut toc = Vec::new();
    if let Some(root) = doc.bookmarks().root() {
        collect_toc(root, 0, &sizes, &mut toc);
    }
    timer.mark("sizes and outline ready");
    Ok(Metadata { sizes, toc })
}
fn collect_toc(
    bookmark: PdfBookmark<'_>,
    depth: usize,
    sizes: &[PageSize],
    result: &mut Vec<TocEntry>,
) {
    if depth > 48 || result.len() > 20000 {
        return;
    }
    for bookmark in std::iter::once(bookmark.clone()).chain(bookmark.iter_siblings()) {
        let action = bookmark.action();
        let destination = bookmark.destination().or_else(|| {
            action
                .as_ref()
                .and_then(|a| a.as_local_destination_action())
                .and_then(|a| a.destination().ok())
        });
        if let Some(dest) = destination
            && let Ok(index) = dest.page_index()
            && let Some(size) = sizes.get(index as usize)
        {
            let y = match dest.view_settings().ok() {
                Some(PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_, y, _))
                | Some(PdfDestinationViewSettings::FitPageHorizontallyToWindow(y)) => {
                    y.map(|p| p.value)
                }
                _ => None,
            };
            result.push(TocEntry {
                title: bookmark.title().unwrap_or_else(|| "Untitled".into()),
                page: index as usize,
                fraction: y
                    .map(|y| (1.0 - y / size.height).clamp(0.0, 1.0))
                    .unwrap_or(0.0),
                depth,
            });
        }
        if let Some(child) = bookmark.iter_direct_children().next() {
            collect_toc(child, depth + 1, sizes, result);
        }
    }
}
fn normalized(rect: PdfRect, page: &PdfPage<'_>) -> Rect {
    // Let PDFium account for crop boxes and intrinsic /Rotate values as well.
    let config = PdfRenderConfig::new().set_fixed_size(10000, 10000);
    let a = page.points_to_pixels(rect.left(), rect.top(), &config);
    let b = page.points_to_pixels(rect.right(), rect.bottom(), &config);
    match (a, b) {
        (Ok((ax, ay)), Ok((bx, by))) => Rect::from_two_pos(
            pos2(ax as f32 / 10000.0, ay as f32 / 10000.0),
            pos2(bx as f32 / 10000.0, by as f32 / 10000.0),
        ),
        _ => Rect::NOTHING,
    }
}
pub fn glyphs(doc: &PdfDocument<'_>, index: usize) -> Result<Vec<Glyph>> {
    let page = doc.pages().get(index as i32)?;
    let text = page.text()?;
    Ok(text
        .chars()
        .iter()
        .map(|c| Glyph {
            text: c.unicode_string().unwrap_or_default(),
            rect: c
                .loose_bounds()
                .or_else(|_| c.tight_bounds())
                .map(|r| normalized(r, &page))
                .unwrap_or(Rect::NOTHING),
        })
        .collect())
}

pub fn links(doc: &PdfDocument<'_>, index: usize) -> Result<Vec<Link>> {
    let page = doc.pages().get(index as i32)?;
    Ok(page
        .links()
        .iter()
        .filter_map(|link| {
            let action = link.action();
            // Only local navigation is actionable. Never execute PDF launch actions,
            // scripts, external files or arbitrary URI schemes.
            let destination = link.destination().or_else(|| {
                action
                    .as_ref()
                    .and_then(|action| action.as_local_destination_action())
                    .and_then(|action| action.destination().ok())
            })?;
            let target = destination.page_index().ok()?;
            let target_page = doc.pages().get(target).ok()?;
            let bounds = target_page
                .boundaries()
                .crop()
                .or_else(|_| target_page.boundaries().media())
                .ok()?
                .bounds;
            let coordinates = match destination.view_settings().ok()? {
                PdfDestinationViewSettings::SpecificCoordinatesAndZoom(x, y, _)
                    if x.is_some() || y.is_some() =>
                {
                    Some((x.unwrap_or(bounds.left()), y.unwrap_or(bounds.top())))
                }
                PdfDestinationViewSettings::FitPageHorizontallyToWindow(Some(y))
                | PdfDestinationViewSettings::FitBoundsHorizontallyToWindow(Some(y)) => {
                    Some((bounds.left(), y))
                }
                PdfDestinationViewSettings::FitPageVerticallyToWindow(Some(x))
                | PdfDestinationViewSettings::FitBoundsVerticallyToWindow(Some(x)) => {
                    Some((x, bounds.top()))
                }
                PdfDestinationViewSettings::FitPageToRectangle(rect) => {
                    Some((rect.left(), rect.top()))
                }
                _ => None,
            };
            let position = coordinates.and_then(|(x, y)| {
                if !x.value.is_finite() || !y.value.is_finite() {
                    return None;
                }
                let config = PdfRenderConfig::new().set_fixed_size(10000, 10000);
                target_page
                    .points_to_pixels(x, y, &config)
                    .ok()
                    .map(|(x, y)| {
                        pos2(
                            (x as f32 / 10000.0).clamp(0.0, 1.0),
                            (y as f32 / 10000.0).clamp(0.0, 1.0),
                        )
                    })
            });
            let rect = normalized(link.rect().ok()?, &page);
            rect.is_positive().then_some(Link {
                rect,
                page: target as usize,
                position,
            })
        })
        .collect())
}
pub fn search_page(doc: &PdfDocument<'_>, index: usize, query: &str) -> Result<Vec<Match>> {
    if query.is_empty() {
        return Ok(vec![]);
    }
    let page = doc.pages().get(index as i32)?;
    let text = page.text()?;
    let options = PdfSearchOptions::new().match_case(query.chars().any(char::is_uppercase));
    let search = text.search(query, &options)?;
    Ok(search
        .iter(PdfSearchDirection::SearchForward)
        .map(|segments| Match {
            page: index,
            rects: segments
                .iter()
                .map(|s| normalized(s.bounds(), &page))
                .collect(),
        })
        .collect())
}

pub fn check(library: Option<&Path>, path: Option<&Path>) -> Result<()> {
    let pdfium = bind(library)?;
    println!("PDFium: OK");
    if let Some(path) = path {
        let doc = pdfium.load_pdf_from_file(path, None)?;
        let meta = metadata(&doc)?;
        println!(
            "Pages: {}\nOutline entries: {}",
            meta.sizes.len(),
            meta.toc.len()
        );
        let page = doc.pages().get(0)?;
        let bitmap = page.render_with_config(&PdfRenderConfig::new().set_target_width(1600))?;
        let rgba = bitmap.as_rgba_bytes();
        if rgba.len() != bitmap.width() as usize * bitmap.height() as usize * 4 {
            bail!("Invalid bitmap length");
        }
        let nonwhite = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] < 240 || p[1] < 240 || p[2] < 240)
            .count();
        println!(
            "Rendering: {} x {}, {} non-white pixels\nText characters: {}",
            bitmap.width(),
            bitmap.height(),
            nonwhite,
            glyphs(&doc, 0)?.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_cache_keys_include_both_dimensions() {
        let first = RenderKey {
            document: 1,
            page: 0,
            width: 1200,
            height: 1697,
        };
        let second = RenderKey {
            height: 1698,
            ..first
        };
        assert_eq!(std::collections::HashSet::from([first, second]).len(), 2);
    }

    #[test]
    #[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
    fn embedded_links_resolve_direct_and_named_destinations_without_external_actions() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("links.pdf");
        let engine = bind(None).unwrap();
        let doc = engine.load_pdf_from_file(&path, None).unwrap();
        let first = links(&doc, 0).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].page, 1);
        let position = first[0].position.unwrap();
        assert!((position.y - 0.3).abs() < 0.001);
        assert_eq!(position.x, 0.0);
        assert_eq!(first[1].page, 2);
        assert!(first[1].position.is_none());
        let rotated = links(&doc, 2).unwrap();
        assert_eq!(rotated.len(), 1);
        let expected = crate::geometry::rotate(first[0].rect.center(), 1);
        assert!(rotated[0].rect.center().distance(expected) < 0.001);
    }

    #[test]
    #[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
    fn worker_skips_obsolete_zoom_requests_and_renders_current_target() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("zoom-targets.pdf");
        let worker = Worker::start(None, egui::Context::default(), true);
        worker.document.store(1, Ordering::Relaxed);
        let current = RenderKey {
            document: 1,
            page: 0,
            width: 240,
            height: 320,
        };
        let obsolete = RenderKey {
            width: 2400,
            height: 3200,
            ..current
        };
        worker.set_render_targets(std::iter::once(current));
        worker.sender.send(Request::Open { id: 1, path }).unwrap();
        worker.sender.send(Request::Render(obsolete)).unwrap();
        worker.sender.send(Request::Render(current)).unwrap();
        let next = || {
            worker
                .receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
        };
        assert!(matches!(next(), Response::Opened { .. }));
        assert!(matches!(next(), Response::RenderSkipped(key) if key == obsolete));
        match next() {
            Response::Image { key, image } => {
                assert_eq!(key, current);
                assert_eq!(image.size, [240, 320]);
                assert!(image.pixels.iter().any(|pixel| pixel.r() < 128));
            }
            _ => panic!("expected current raster"),
        }
    }

    #[test]
    #[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
    fn worker_renders_exact_pixel_dimensions_including_intrinsic_rotation() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("pixel-grid.pdf");
        let worker = Worker::start(None, egui::Context::default(), true);
        worker.document.store(1, Ordering::Relaxed);
        worker.sender.send(Request::Open { id: 1, path }).unwrap();
        assert!(matches!(
            worker
                .receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap(),
            Response::Opened { id: 1, .. }
        ));
        for (page, width, height) in [(0, 1191, 1589), (1, 1487, 2479), (2, 1603, 1201)] {
            let key = RenderKey {
                document: 1,
                page,
                width,
                height,
            };
            worker.sender.send(Request::Render(key)).unwrap();
            match worker
                .receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
            {
                Response::Image {
                    key: rendered,
                    image,
                } => {
                    assert_eq!(rendered, key);
                    assert_eq!(image.size, [width as usize, height as usize]);
                    assert_eq!(image.pixels.len(), image.size[0] * image.size[1]);
                    assert!(image.pixels.iter().any(|pixel| pixel.r() < 128));
                }
                _ => panic!("expected a rendered page"),
            }
        }
    }
    #[test]
    #[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
    fn real_engine_renders_searches_and_reads_nested_outline() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.pdf("fixture.pdf");
        let engine = bind(None).unwrap();
        let _shared_engine = bind(None).expect("reuse the process-wide PDFium binding");
        let doc = engine.load_pdf_from_file(&path, None).unwrap();
        let meta = metadata(&doc).unwrap();
        assert_eq!(meta.sizes.len(), 3);
        assert_eq!(meta.toc.len(), 3);
        assert_eq!(meta.toc[0].title, "First chapter");
        assert_eq!(meta.toc[1].depth, 1);
        assert!((meta.toc[1].fraction - 0.3).abs() < 0.001);
        assert_eq!(meta.sizes[2].width, 800.0);
        assert_eq!(meta.sizes[2].height, 600.0);
        for index in 0..3 {
            let glyphs = glyphs(&doc, index).unwrap();
            let text = glyphs.iter().map(|g| g.text.as_str()).collect::<String>();
            assert!(text.contains("Alpha beta Pdvim"));
            let hits = search_page(&doc, index, "alpha").unwrap();
            assert_eq!(hits.len(), 2);
            assert_eq!(search_page(&doc, index, "ALPHA").unwrap().len(), 0);
            let rect = hits[0].rects[0];
            assert!(rect.is_positive());
            assert!(
                rect.min.x >= 0.0 && rect.max.x <= 1.0 && rect.min.y >= 0.0 && rect.max.y <= 1.0
            );
            let page = doc.pages().get(index as i32).unwrap();
            let bitmap = page
                .render_with_config(&PdfRenderConfig::new().set_target_width(1200))
                .unwrap();
            let rgba = bitmap.as_rgba_bytes();
            assert!(
                rgba.as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[0] < 128)
                    .count()
                    > 100
            );
            let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
            let mut ink = 0;
            for y in
                (rect.min.y * h as f32) as usize..((rect.max.y * h as f32).ceil() as usize).min(h)
            {
                for x in (rect.min.x * w as f32) as usize
                    ..((rect.max.x * w as f32).ceil() as usize).min(w)
                {
                    if rgba[(y * w + x) * 4] < 128 {
                        ink += 1;
                    }
                }
            }
            assert!(ink > 50, "search box misses rendered text on page {index}");
        }
    }
}
