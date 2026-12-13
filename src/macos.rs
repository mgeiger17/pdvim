use anyhow::Result;
use eframe::egui;
use objc2::{
    DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_app_kit::NSApplicationWillFinishLaunchingNotification;
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject,
    NSObjectProtocol,
};
use pdvim::{
    app::{Launch, Pdvim},
    config::Config,
    state::Store,
};
use std::{cell::RefCell, ffi::CStr, os::unix::ffi::OsStrExt, path::PathBuf, sync::mpsc};

// Standard Apple Event codes: kCoreEventClass, kAEOpenDocuments, keyDirectObject.
const CORE_EVENT: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

struct OpenFiles {
    sender: mpsc::Sender<Vec<PathBuf>>,
    context: RefCell<Option<egui::Context>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = OpenFiles]
    struct DocumentHandler;

    unsafe impl NSObjectProtocol for DocumentHandler {}

    impl DocumentHandler {
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn will_finish_launching(&self, _notification: &NSNotification) {
            // AppKit installs its own handlers before this notification. Replace
            // only Open Documents, before the queued cold-launch event is sent.
            // The selector has NSAppleEventManager's two-descriptor signature.
            unsafe {
                NSAppleEventManager::sharedAppleEventManager()
                    .setEventHandler_andSelector_forEventClass_andEventID(
                        self, sel!(handleOpenDocuments:withReplyEvent:), CORE_EVENT, OPEN_DOCUMENTS,
                    );
            }
        }

        #[unsafe(method(handleOpenDocuments:withReplyEvent:))]
        fn handle_open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let paths = document_paths(event);
            if !paths.is_empty() && self.ivars().sender.send(paths).is_ok()
                && let Some(ctx) = self.ivars().context.borrow().as_ref()
            {
                ctx.request_repaint();
            }
        }
    }
);

fn document_paths(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
    let Some(list) = event.paramDescriptorForKeyword(DIRECT_OBJECT) else {
        return Vec::new();
    };
    (1..=list.numberOfItems())
        .filter_map(|index| {
            let url = list.descriptorAtIndex(index)?.fileURLValue()?;
            if !url.isFileURL() {
                return None;
            }
            // The URL owns this null-terminated filesystem representation.
            let bytes = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) };
            Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes.to_bytes())))
        })
        .collect()
}

pub(super) fn run(
    native: eframe::NativeOptions,
    config: Config,
    store: Store,
    launch: Launch,
) -> Result<()> {
    let mtm = MainThreadMarker::new().expect("macOS UI must run on the main thread");
    let (sender, receiver) = mpsc::channel();
    let allocated = DocumentHandler::alloc(mtm).set_ivars(OpenFiles {
        sender,
        context: RefCell::new(None),
    });
    // NSObject's initializer does not inspect the already initialized Rust ivars.
    let handler: Retained<DocumentHandler> = unsafe { msg_send![super(allocated), init] };
    let notifications = NSNotificationCenter::defaultCenter();
    // Observe startup without replacing winit's lifecycle delegate. The handler
    // stays alive until the observer and Apple Event registration are removed.
    unsafe {
        notifications.addObserver_selector_name_object(
            &handler,
            sel!(applicationWillFinishLaunching:),
            Some(NSApplicationWillFinishLaunchingNotification),
            None,
        );
    }
    let result = eframe::run_native(
        "Pdvim",
        native,
        Box::new(|cc| {
            *handler.ivars().context.borrow_mut() = Some(cc.egui_ctx.clone());
            let mut app = Pdvim::new(cc, config, store, launch);
            app.set_file_requests(receiver, &cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    // The observer is the same live NSObject registered above.
    unsafe {
        notifications.removeObserver(&handler);
    }
    NSAppleEventManager::sharedAppleEventManager()
        .removeEventHandlerForEventClass_andEventID(CORE_EVENT, OPEN_DOCUMENTS);
    result.map_err(|error| anyhow::anyhow!("GUI error: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSString, NSURL};

    #[test]
    fn open_document_events_preserve_all_paths_and_special_characters() {
        let paths = ["/tmp/First PDF.pdf", "/tmp/Gr\u{00fc}\u{00df}e #100%.PDF"];
        let event = NSAppleEventDescriptor::recordDescriptor();
        let list = NSAppleEventDescriptor::listDescriptor();
        for path in paths {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let descriptor = NSAppleEventDescriptor::descriptorWithFileURL(&url);
            list.insertDescriptor_atIndex(&descriptor, 0);
        }
        event.setParamDescriptor_forKeyword(&list, DIRECT_OBJECT);
        // Cocoa's filesystem representation uses decomposed Unicode on macOS.
        assert_eq!(
            document_paths(&event),
            [
                PathBuf::from(paths[0]),
                PathBuf::from("/tmp/Gru\u{0308}\u{00df}e #100%.PDF"),
            ]
        );
    }

    #[test]
    fn empty_or_malformed_open_events_do_not_open_a_document() {
        let event = NSAppleEventDescriptor::recordDescriptor();
        assert!(document_paths(&event).is_empty());
        let list = NSAppleEventDescriptor::listDescriptor();
        list.insertDescriptor_atIndex(&NSAppleEventDescriptor::descriptorWithInt32(42), 0);
        event.setParamDescriptor_forKeyword(&list, DIRECT_OBJECT);
        assert!(document_paths(&event).is_empty());
    }
}
