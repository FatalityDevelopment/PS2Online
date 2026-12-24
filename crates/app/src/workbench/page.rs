//! What the pages in the editor area are made of, so that they look alike: one header, one toolbar and its buttons,
//! section titles, side text, and what a page says when it has nothing to show.

use gpui_kit::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px, relative,
};

use crate::{
    base::icons::{Glyph, icon},
    theme,
};

pub const SECTION: f32 = 14.;

pub fn section_title(text: impl Into<SharedString>) -> gpui_kit::Div {
    div().text_size(px(SECTION)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(text.into())
}

/// The row of tools across the top of a page.
pub fn toolbar() -> gpui_kit::Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .px(px(12.))
        .py(px(6.))
        .border_b_1()
        .border_color(theme::widget_border())
}

/// A tool: an icon with an optional label; `active` for the page's main action, or one that is on.
pub fn tool(
    id: impl Into<SharedString>,
    glyph: Glyph,
    label: Option<String>,
    enabled: bool,
    active: bool,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .flex()
        .items_center()
        .gap(px(4.))
        .h(px(24.))
        .px(px(7.))
        .rounded(px(4.))
        .border_1()
        .border_color(if active { theme::focus_border() } else { theme::input_border() })
        .bg(if active { theme::button_bg() } else { theme::input_bg() })
        .when(active, |d| d.text_color(theme::button_fg()))
        .when(!enabled, |d| d.opacity(0.4))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(theme::dropdown_border())))
        .child(icon(glyph, px(14.)).when(active, |i| i.text_color(theme::button_fg())))
        .children(label)
}

/// A tool that opens a menu, as high as [`tool`]: give it `dropdown_menu`.
pub fn picker(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
) -> gpui_kit::component::button::Button {
    menu_tool(id).label(label).dropdown_caret(true).max_w(px(260.))
}

/// The "…" beside tools: a menu of what is used less.
pub fn more(id: impl Into<gpui_kit::ElementId>) -> gpui_kit::component::button::Button {
    menu_tool(id).child(icon(crate::base::icons::ELLIPSIS, px(14.)))
}

fn menu_tool(id: impl Into<gpui_kit::ElementId>) -> gpui_kit::component::button::Button {
    use gpui_kit::component::{Sizable, Size};
    // The size whose text is the workbench's 13 px.
    gpui_kit::component::button::Button::new(id)
        .with_size(Size::Size(px(13. / 0.875)))
        .h(px(24.))
        .px(px(7.))
        .rounded(px(4.))
        .border_color(theme::input_border())
        .bg(theme::input_bg())
}

/// The line between groups of tools.
pub fn separator() -> gpui_kit::Div {
    div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(theme::widget_border())
}

/// A check box: filled while it is on, with a bar when only part of what it stands for is.
pub fn check(on: bool, partly: bool) -> gpui_kit::Div {
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(if on { theme::button_bg() } else { theme::input_border() })
        .bg(if on { theme::button_bg() } else { theme::input_bg() })
        .when(on, |d| {
            d.child(icon(crate::base::icons::CHECK, px(13.)).text_color(theme::button_fg()))
        })
        .when(partly && !on, |d| d.child(div().w(px(8.)).h(px(2.)).bg(theme::foreground())))
}

/// What went wrong, in the workbench's error colour.
pub fn problem(text: impl Into<SharedString>) -> gpui_kit::Div {
    div().text_color(gpui_kit::rgb(0xf48771)).child(text.into())
}

/// Text that explains, beside what the page is about.
pub fn muted(text: impl Into<SharedString>) -> gpui_kit::Div {
    div().text_color(theme::description_foreground()).line_height(relative(1.4)).child(text.into())
}

/// A page with nothing to show: what it would show, and what to press to get there.
pub fn empty(
    glyph: Glyph,
    text: impl Into<SharedString>,
    action: Option<AnyElement>,
) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .p(px(24.))
        .child(icon(glyph, px(40.)).text_color(theme::description_foreground()))
        .child(muted(text).max_w(px(420.)).text_center().line_height(relative(1.5)))
        .children(action)
        .into_any_element()
}
