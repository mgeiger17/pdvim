use serde::{Deserialize, Serialize};

macro_rules! actions {
    ($($variant:ident => ($id:literal, $name:literal)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Action { $($variant),+ }
        impl Action {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn id(self) -> &'static str { match self { $(Self::$variant => $id),+ } }
            pub fn title(self) -> &'static str { match self { $(Self::$variant => $name),+ } }
            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|a| a.id() == id)
            }
        }
    }
}

actions! {
    ScrollLeft => ("scroll_left", "Scroll Left"),
    ScrollDown => ("scroll_down", "Scroll Down"),
    ScrollUp => ("scroll_up", "Scroll Up"),
    ScrollRight => ("scroll_right", "Scroll Right"),
    NextPage => ("next_page", "Next Page - Preserve Position"),
    PreviousPage => ("previous_page", "Previous Page - Preserve Position"),
    GoToPage => ("goto_page", "Go to Page"),
    SearchForward => ("search_forward", "Search Forward"),
    SearchBackward => ("search_backward", "Search Backward"),
    NextMatch => ("next_match", "Next Search Match"),
    PreviousMatch => ("previous_match", "Previous Search Match"),
    CopySelection => ("copy_selection", "Copy Selected Text"),
    HighlightSelection => ("highlight_selection", "Highlight Selected Text"),
    ListHighlights => ("list_highlights", "Search Document Highlights"),
    DeleteHighlight => ("delete_highlight", "Delete Document Highlight"),
    ZoomIn => ("zoom_in", "Zoom In"),
    ZoomOut => ("zoom_out", "Zoom Out"),
    FitWidth => ("fit_width", "Fit Page Width"),
    FitHeight => ("fit_height", "Fit Page Height"),
    AlignPage => ("align_page", "Align Current Page and Fit Height"),
    ToggleDoublePage => ("toggle_double_page", "Toggle Double Page View"),
    CommandPalette => ("command_palette", "Open Command Palette"),
    EditConfig => ("edit_config", "Edit Config"),
    ToggleToolbar => ("toggle_toolbar", "Toggle Toolbar"),
    ToggleTheme => ("toggle_theme", "Toggle Light/Dark Theme"),
    UseDarkTheme => ("use_dark_theme", "Use Dark Theme"),
    UseLightTheme => ("use_light_theme", "Use Light Theme"),
    UseCustomTheme => ("use_custom_theme", "Use Custom Theme"),
    OpenFile => ("open_file", "Open File Explorer"),
    RecentFiles => ("recent_files", "Open Recent File"),
    FindPdf => ("find_pdf", "Find PDF in Home Directory"),
    NewWindow => ("new_window", "New Window with File Search"),
    FirstPage => ("first_page", "Go to Document Start"),
    LastPage => ("last_page", "Go to Document End"),
    SetMark => ("set_mark", "Set Global Mark"),
    GotoMark => ("goto_mark", "Go to Global Mark"),
    ListMarks => ("list_marks", "List Global Marks"),
    DeleteMark => ("delete_mark", "Delete Global Mark"),
    PreviousFile => ("previous_file", "Switch to Previous File"),
    OpenInBrowser => ("open_in_browser", "Open Current PDF in Browser"),
    CopyFilePath => ("copy_file_path", "Copy Absolute File Path"),
    TableOfContents => ("table_of_contents", "Open Table of Contents"),
    RotateClockwise => ("rotate_clockwise", "Rotate Document Clockwise"),
    RotateCounterclockwise => ("rotate_counterclockwise", "Rotate Document Counterclockwise"),
    CloseWindow => ("close_window", "Close Window"),
    Cancel => ("cancel", "Cancel or Clear Selection"),
}

impl Action {
    pub fn is_scroll(self) -> bool {
        matches!(
            self,
            Self::ScrollLeft | Self::ScrollDown | Self::ScrollUp | Self::ScrollRight
        )
    }
}
