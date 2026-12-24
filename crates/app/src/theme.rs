//! VS Code's "Dark Modern" tokens.
//! Hex is 0xRRGGBB, or 0xRRGGBBAA where the CSS token has an alpha.

use gpui_kit::{Rgba, rgb, rgba};

pub const UI_FONT: &str = "Segoe UI";
pub const MONO_FONT: &str = "Consolas";

pub fn foreground() -> Rgba {
    rgb(0xcccccc)
}
pub fn description_foreground() -> Rgba {
    rgb(0x9d9d9d)
}
pub fn focus_border() -> Rgba {
    rgb(0x0078d4)
}
pub fn text_link() -> Rgba {
    rgb(0x4daafc)
}

pub fn title_bar_bg() -> Rgba {
    rgb(0x181818)
}
pub fn title_bar_border() -> Rgba {
    rgb(0x2b2b2b)
}
pub fn command_center_bg() -> Rgba {
    rgba(0xffffff0d)
}
pub fn command_center_border() -> Rgba {
    rgba(0xffffff26)
}
pub fn command_center_hover() -> Rgba {
    rgba(0xffffff14)
}

pub fn side_bar_border() -> Rgba {
    rgb(0x2b2b2b)
}

pub fn editor_bg() -> Rgba {
    rgb(0x1f1f1f)
}
/// `--vscode-editorWidget-background`.
pub fn editor_widget_bg() -> Rgba {
    rgb(0x202020)
}
pub fn tabs_bg() -> Rgba {
    rgb(0x181818)
}
pub fn tabs_border() -> Rgba {
    rgb(0x2b2b2b)
}
pub fn tab_active_fg() -> Rgba {
    rgb(0xffffff)
}
pub fn tab_inactive_fg() -> Rgba {
    rgb(0x9d9d9d)
}
pub fn tab_active_border_top() -> Rgba {
    rgb(0x0078d4)
}

pub fn panel_bg() -> Rgba {
    rgb(0x181818)
}
pub fn panel_border() -> Rgba {
    rgb(0x2b2b2b)
}
pub fn panel_title_active_fg() -> Rgba {
    rgb(0xcccccc)
}
pub fn panel_title_inactive_fg() -> Rgba {
    rgb(0x9d9d9d)
}

pub fn status_bar_bg() -> Rgba {
    rgb(0x181818)
}
pub fn status_bar_border() -> Rgba {
    rgb(0x2b2b2b)
}
pub fn status_item_hover() -> Rgba {
    rgba(0xf1f1f133)
}

pub fn list_hover() -> Rgba {
    rgb(0x2a2d2e)
}
pub fn list_inactive_selection() -> Rgba {
    rgb(0x37373d)
}
pub fn toolbar_hover() -> Rgba {
    rgba(0x5a5d5e50)
}

pub fn dropdown_bg() -> Rgba {
    rgb(0x313131)
}
pub fn dropdown_border() -> Rgba {
    rgb(0x3c3c3c)
}
pub fn button_bg() -> Rgba {
    rgb(0x0078d4)
}
pub fn button_hover() -> Rgba {
    rgb(0x026ec1)
}
pub fn button_fg() -> Rgba {
    rgb(0xffffff)
}

pub fn keybinding_bg() -> Rgba {
    rgba(0x8080802b)
}
pub fn keybinding_border() -> Rgba {
    rgba(0x33333399)
}

pub fn sash_hover() -> Rgba {
    rgb(0x0078d4)
}
pub fn close_hover() -> Rgba {
    rgb(0xe81123)
}
pub fn editor_group_border() -> Rgba {
    rgba(0xffffff17)
}
/// `editorGroup.dropBackground`: over a group or tab bar a dragged tab would drop on.
pub fn editor_group_drop_bg() -> Rgba {
    rgba(0x53595d80)
}
pub fn list_active_selection() -> Rgba {
    rgb(0x04395e)
}
pub fn quick_input_bg() -> Rgba {
    rgb(0x222222)
}
pub fn widget_border() -> Rgba {
    rgb(0x313131)
}
pub fn input_bg() -> Rgba {
    rgb(0x313131)
}
pub fn input_border() -> Rgba {
    rgb(0x3c3c3c)
}

/// Puts these tokens into gpui-component's theme, so its menus, command palette and code editor use VS Code's
/// colours and sizes too (13px UI text, Consolas 14px in the editor).
pub fn apply(cx: &mut gpui_kit::App) {
    use gpui_kit::{
        Hsla,
        component::{Theme, ThemeMode},
        px,
    };
    let h = |c: Rgba| Hsla::from(c);
    Theme::change(ThemeMode::Dark, None, cx);
    let t = Theme::global_mut(cx);
    t.font_family = UI_FONT.into();
    t.font_size = px(13.);
    t.mono_font_family = MONO_FONT.into();
    t.mono_font_size = px(14.);
    t.radius = px(4.);
    let c = &mut t.colors;
    c.background = h(editor_bg());
    c.foreground = h(foreground());
    c.border = h(widget_border());
    c.muted = h(input_bg());
    c.muted_foreground = h(description_foreground());
    c.popover = h(rgb(0x1f1f1f));
    c.popover_foreground = h(foreground());
    c.accent = h(rgb(0x0078d4));
    c.accent_foreground = h(rgb(0xffffff));
    c.list = h(quick_input_bg());
    c.list_hover = h(list_hover());
    c.list_active = h(list_active_selection());
    c.list_active_border = h(focus_border());
    c.list_highlight_foreground = h(rgb(0x2aaaff));
    c.input = h(input_border());
    c.ring = h(focus_border());
    c.caret = h(rgb(0xaeafad));
    c.selection = h(rgb(0x264f78));
    c.primary = h(button_bg());
    c.primary_hover = h(button_hover());
    c.primary_foreground = h(button_fg());
    c.secondary = h(input_bg());
    c.secondary_hover = h(dropdown_border());
    c.secondary_foreground = h(foreground());
    c.title_bar = h(title_bar_bg());
    c.title_bar_border = h(title_bar_border());
    c.scrollbar = h(rgba(0x00000000));
    c.scrollbar_thumb = h(rgba(0x79797966));
    c.scrollbar_thumb_hover = h(rgba(0x646464b3));
    c.link = h(text_link());
}
