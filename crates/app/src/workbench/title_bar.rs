//! The title bar: app icon, the menu bar, the command center, the layout
//! toggles and Windows' caption buttons. The menus are gpui-component's in-window menu bar, filled from the menu
//! registry, so each item shows its keybinding and runs its command.

use std::sync::Arc;

use gpui_kit::{
    App, AppContext, Context, Entity, Image, ImageFormat, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
    WindowControlArea, base::GlobalState, canvas, component::menu::AppMenuBar, div, img,
    prelude::FluentBuilder, px, rgb,
};

use super::{TITLE_BAR_HEIGHT, Workbench};
use crate::{
    base::icons::{self, Glyph, icon, icon16},
    platform::{commands, menus},
    theme,
};

pub struct MenuBar {
    bar: Entity<AppMenuBar>,
    logo: Arc<Image>,
}

impl MenuBar {
    /// The menu bar shows the menus [`install_menus`] put in place before the window opened.
    pub fn new(_: &mut Window, cx: &mut App) -> Entity<Self> {
        let bar = AppMenuBar::new(cx);
        cx.new(|_| Self {
            bar,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/ps2online-icon.png").to_vec(),
            )),
        })
    }
}

impl Render for MenuBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .h_full()
            .child(img(self.logo.clone()).flex_none().size(px(16.)).ml(px(13.)).mr(px(9.)))
            .child(div().h(px(26.)).flex().items_center().child(self.bar.clone()))
    }
}

/// Builds the menus from the registry for the window's menu bar (and the platform's).
pub fn install_menus(cx: &mut App) {
    let owned = menus::build(cx).into_iter().map(|m| m.owned()).collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    let menus = menus::build(cx);
    cx.set_menus(menus);
}

/// Called by `menus::refresh`: the menu bar shows the rebuilt menus (check marks, disabled items).
pub fn reload_menus(cx: &mut App) {
    install_menus(cx);
    let bar = super::read(cx, |wb, cx| wb.menu_bar.read(cx).bar.clone());
    if let Some(bar) = bar {
        bar.update(cx, |bar, cx| bar.reload(cx));
    }
}

fn title_action(
    id: &'static str,
    glyph: Glyph,
    title: &'static str,
    command: &'static str,
    cx: &mut Context<Workbench>,
) -> impl IntoElement {
    div()
        .id(id)
        .tooltip(super::parts::command_tooltip(title, command))
        .w(px(28.))
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .hover(|s| s.bg(theme::toolbar_hover()))
        .child(icon16(glyph))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, _: &MouseDownEvent, window, cx| {
                claim_press(window, cx);
                commands::execute(command, window, cx)
            }),
        )
}

/// Claims a press on the title bar: unclaimed, Windows takes it as the start of a window drag, so the release (and
/// so a click) never arrives, and two presses are a caption double-click, which maximises or restores the window.
fn claim_press(window: &mut Window, cx: &mut App) {
    cx.stop_propagation();
    window.prevent_default();
}

/// Windows' caption buttons, as plain buttons acting on the press. They are not marked as window control areas: GPUI
/// answers Windows' hit test from the last mouse position it saw, which is stale while the pointer moves over the
/// caption, so the buttons beside them were taken for Minimise; and Windows' own caption-button tracking made each
/// press need a second one.
fn window_control(
    id: &'static str,
    glyph: Glyph,
    area: WindowControlArea,
    close: bool,
) -> impl IntoElement {
    div()
        .id(id)
        .group(id)
        .w(px(46.))
        .h(px(TITLE_BAR_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .hover(
            move |s| {
                if close { s.bg(theme::close_hover()) } else { s.bg(theme::toolbar_hover()) }
            },
        )
        .child(icon16(glyph).when(close, |i| i.group_hover(id, |s| s.text_color(rgb(0xffffff)))))
        // On the press, claimed: unclaimed, a press on the title bar starts Windows' window drag, and the release
        // (and so a click) never arrives.
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            claim_press(window, cx);
            match area {
                WindowControlArea::Min => window.minimize_window(),
                WindowControlArea::Max => toggle_maximized(window),
                WindowControlArea::Close => super::editors::close_window(window, cx),
                WindowControlArea::Drag => {}
            }
        })
}

/// Minimise, maximise or restore (the MCP server's ui_window).
pub fn set_window_state(window: &mut Window, action: &str) {
    match action {
        "minimize" => window.minimize_window(),
        "maximize" if !is_maximized(window) => toggle_maximized(window),
        "restore" => restore_window(window),
        _ => {}
    }
}

/// Back to its normal size from minimised or maximised.
#[cfg(windows)]
fn restore_window(window: &Window) {
    unsafe extern "system" {
        fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
    }
    const SW_RESTORE: i32 = 9;
    if let Some(h) = hwnd(window) {
        unsafe { ShowWindowAsync(h, SW_RESTORE) };
    }
}

#[cfg(not(windows))]
fn restore_window(window: &Window) {
    window.activate_window();
}

/// Shows the window over the others, also from minimised.
pub fn bring_to_front(window: &Window) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsIconic(hwnd: isize) -> i32;
            fn SetForegroundWindow(hwnd: isize) -> i32;
        }
        if let Some(h) = hwnd(window) {
            if unsafe { IsIconic(h) } != 0 {
                restore_window(window);
            }
            unsafe { SetForegroundWindow(h) };
        }
    }
    #[cfg(not(windows))]
    window.activate_window();
}

/// Whether the window is maximised, as Windows says (GPUI's own answer does not follow a window that draws its
/// own title bar).
#[cfg(windows)]
fn is_maximized(window: &Window) -> bool {
    unsafe extern "system" {
        fn IsZoomed(hwnd: isize) -> i32;
    }
    hwnd(window).is_some_and(|h| unsafe { IsZoomed(h) } != 0)
}

#[cfg(not(windows))]
fn is_maximized(window: &Window) -> bool {
    window.is_maximized()
}

#[cfg(windows)]
pub fn hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // The trait's window_handle (Window has an inherent one of the same name for GPUI's handle).
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// There is none away from Windows.
#[cfg(not(windows))]
pub fn hwnd(_: &Window) -> Option<isize> {
    None
}

/// Maximise, or restore a maximised window (GPUI can maximise one but has no call to restore it).
#[cfg(windows)]
fn toggle_maximized(window: &Window) {
    unsafe extern "system" {
        fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
    }
    const SW_MAXIMIZE: i32 = 3;
    const SW_RESTORE: i32 = 9;
    if let Some(h) = hwnd(window) {
        let cmd = if is_maximized(window) { SW_RESTORE } else { SW_MAXIMIZE };
        unsafe { ShowWindowAsync(h, cmd) };
    }
}

#[cfg(not(windows))]
fn toggle_maximized(window: &Window) {
    window.zoom_window();
}

pub fn render(
    wb: &mut Workbench,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> impl IntoElement {
    let maximized = is_maximized(window);
    // As the CSS grid `1fr minmax(160px, 600px) 1fr`: the menus keep their width, the command center takes what
    // is left up to 600px, centred in it.
    let center = div().flex().flex_1().min_w(px(160.)).justify_center().px(px(8.)).child(
        div()
            .id("command-center")
            .w_full()
            .max_w(px(600.))
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .bg(theme::command_center_bg())
            .border_1()
            .border_color(theme::command_center_border())
            .rounded(px(6.))
            .text_size(px(12.))
            .hover(|s| s.bg(theme::command_center_hover()))
            .relative()
            .child({
                let bounds = wb.command_center.clone();
                canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().size_full()
            })
            .child(icon(icons::SEARCH, px(14.)))
            .child("PS2Online")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, window, cx| {
                    claim_press(window, cx);
                    commands::execute("workbench.action.showCommands", window, cx)
                }),
            ),
    );

    let panel_icon = if wb.panel_visible { icons::LAYOUT_PANEL } else { icons::LAYOUT_PANEL_OFF };
    let right = div()
        .flex()
        .flex_none()
        .items_center()
        .h_full()
        .child(div().flex().gap(px(2.)).pr(px(8.)).child(title_action(
            "toggle-panel",
            panel_icon,
            "Toggle Panel",
            "workbench.action.togglePanel",
            cx,
        )))
        .child(window_control("min", icons::CHROME_MINIMIZE, WindowControlArea::Min, false))
        .child(window_control(
            "max",
            if maximized { icons::CHROME_RESTORE } else { icons::CHROME_MAXIMIZE },
            WindowControlArea::Max,
            false,
        ))
        .child(window_control("close", icons::CHROME_CLOSE, WindowControlArea::Close, true));

    div()
        .id("titlebar")
        .window_control_area(WindowControlArea::Drag)
        .h(px(TITLE_BAR_HEIGHT))
        .flex_shrink_0()
        .flex()
        .items_center()
        .bg(theme::title_bar_bg())
        .border_b_1()
        .border_color(theme::title_bar_border())
        .child(div().flex_none().h_full().child(wb.menu_bar.clone()))
        .child(center)
        .child(right)
}
