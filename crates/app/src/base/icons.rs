//! Codicons as GPUI SVG elements, the way Zed draws its icons. The SVGs are `@vscode/codicons/src/icons/*.svg`, embedded in the binary.
//!
//! GPUI tints an SVG with the SVG element's own text colour, which it does not inherit from its parent, so every
//! icon is given a colour here; callers override it with `.text_color(...)`.

use crate::theme;
use gpui_kit::{Pixels, Styled, Svg, px, svg};

macro_rules! codicons {
    ($($name:ident = $file:literal),* $(,)?) => {
        $(pub const $name: Glyph = include_bytes!(concat!("../../assets/icons/", $file, ".svg"));)*
    };
}

pub type Glyph = &'static [u8];

codicons! {
    ACCOUNT = "account",
    ADD = "add",
    ARROW_LEFT = "arrow-left",
    ARROW_RIGHT = "arrow-right",
    ARROW_SWAP = "arrow-swap",
    BELL = "bell",
    CHECK = "check",
    CHEVRON_DOWN = "chevron-down",
    CHEVRON_RIGHT = "chevron-right",
    CHEVRON_UP = "chevron-up",
    CHROME_CLOSE = "chrome-close",
    CHROME_MAXIMIZE = "chrome-maximize",
    CHROME_MINIMIZE = "chrome-minimize",
    CHROME_RESTORE = "chrome-restore",
    CIRCLE_FILLED = "circle-filled",
    CLEAR_ALL = "clear-all",
    CLOSE = "close",
    CLOSE_ALL = "close-all",
    DATABASE = "database",
    DEBUG_CONTINUE = "debug-continue",
    DEBUG_PAUSE = "debug-pause",
    DEBUG_RESTART = "debug-restart",
    DEBUG_START = "debug-start",
    DEBUG_STEP_INTO = "debug-step-into",
    DEBUG_STOP = "debug-stop",
    ELLIPSIS = "ellipsis",
    EYE = "eye",
    EYE_CLOSED = "eye-closed",
    ERROR = "error",
    FILE = "file",
    FILE_BINARY = "file-binary",
    FOLDER = "folder",
    FOLDER_OPENED = "folder-opened",
    DISCARD = "discard",
    NOTE = "note",
    ARROW_UP = "arrow-up",
    COPY = "copy",
    PLAY = "play",
    LAYERS = "layers",
    LIGHTBULB = "lightbulb",
    GRIPPER = "gripper",
    GO_TO_FILE = "go-to-file",
    HOME = "home",
    INFO = "info",
    LAYOUT_PANEL = "layout-panel",
    LAYOUT_PANEL_OFF = "layout-panel-off",
    OUTPUT = "output",
    REFRESH = "refresh",
    SAVE = "save",
    SEARCH = "search",
    SERVER = "server",
    SETTINGS_GEAR = "settings-gear",
    SPLIT_HORIZONTAL = "split-horizontal",
    SYMBOL_MISC = "symbol-misc",
    TRASH = "trash",
    WARNING = "warning",
    SPARKLE = "sparkle",
    HISTORY = "history",
    GLOBE = "globe",
    EDIT = "edit",
    CHEVRON_LEFT = "chevron-left",
    CHIP = "chip",
    PACKAGE = "package",
    SYMBOL_NAMESPACE = "symbol-namespace",
    SYMBOL_FIELD = "symbol-field",
    SCREEN_FULL = "screen-full",
    SCREEN_NORMAL = "screen-normal",
    RECORD = "record",
    LIBRARY = "library",
    PREVIEW = "preview",
    FILTER = "filter",
    WAND = "wand",
    PLAY_CIRCLE = "play-circle",
    LIST_TREE = "list-tree",
    CHECK_ALL = "check-all",
    TARGET = "target",
    UNMUTE = "unmute",
}

/// One codicon at `size` px in the icon foreground colour (`--vscode-icon-foreground`).
pub fn icon(glyph: Glyph, size: Pixels) -> Svg {
    svg().data(glyph).flex_none().size(size).text_color(theme::foreground())
}

pub fn icon16(glyph: Glyph) -> Svg {
    icon(glyph, px(16.))
}
