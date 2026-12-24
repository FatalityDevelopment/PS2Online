//! The workbench: VS Code's layout (title bar, editors, panel, status bar), drawing only what features
//! registered in `platform`. Its state is one entity; features reach it through [`update`] and [`read`].

pub mod editors;
pub mod notifications;
pub mod page;
pub mod parts;
pub mod quick_input;
pub mod title_bar;

use std::{collections::HashMap, rc::Rc};

use gpui_kit::{
    AnyView, App, AppContext, Context, Entity, FocusHandle, Focusable, Global, InteractiveElement,
    IntoElement, MouseButton, MouseMoveEvent, ParentElement, Render, Styled, WeakEntity, Window,
    div, prelude::FluentBuilder, px,
};

use crate::{
    base::storage,
    platform::{
        commands::{self, RunCommand},
        contributions,
    },
    theme,
};
use editors::EditorGroup;
use quick_input::QuickInput;

pub const TITLE_BAR_HEIGHT: f32 = 35.;
pub const STATUS_BAR_HEIGHT: f32 = 22.;

#[derive(Clone, Copy, PartialEq)]
pub enum Sash {
    Panel,
    /// Between editor group `n` and the one to its right.
    EditorGroup(usize),
}

pub struct Workbench {
    pub focus: FocusHandle,
    pub panel_visible: bool,
    pub panel_maximized: bool,
    pub status_bar_visible: bool,
    pub panel_container: &'static str,
    pub panel_height: f32,
    /// Editor groups side by side; always at least one.
    pub groups: Vec<EditorGroup>,
    pub active_group: usize,
    pub quick_input: Option<QuickInput>,
    pub dragging: Option<Sash>,
    /// Where the title bar's command center was drawn last frame: the quick input opens over it, as VS Code's.
    pub command_center: Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    /// Where the editor area was drawn last frame: the sashes between its groups measure from it.
    pub editor_area: Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    pub menu_bar: Entity<title_bar::MenuBar>,
    /// Views features render, each in its own entity (see [`Host`]), by key.
    hosts: HashMap<String, AnyView>,
}

/// Hosts a feature's render function as its own view. Views are drawn after the workbench's own render returns,
/// so a feature's view can read the workbench (Open Editors lists its tabs) without reading it mid-update.
pub struct Host {
    render: contributions::RenderView,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.render)(window, cx)
    }
}

struct Handle(WeakEntity<Workbench>);
impl Global for Handle {}

/// Updates the workbench, when it exists.
pub fn update<R>(
    cx: &mut App,
    f: impl FnOnce(&mut Workbench, &mut Context<Workbench>) -> R,
) -> Option<R> {
    let handle = cx.try_global::<Handle>()?.0.clone();
    handle.update(cx, f).ok()
}

pub fn read<R>(cx: &App, f: impl FnOnce(&Workbench, &App) -> R) -> Option<R> {
    let handle = cx.try_global::<Handle>()?.0.upgrade()?;
    Some(f(handle.read(cx), cx))
}

impl Workbench {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.entity().downgrade();
        cx.set_global(Handle(handle));
        // The remembered containers, when they still exist; else the first of each.
        let pick = |key: &str, cx: &App| {
            let containers = contributions::containers(cx);
            storage::get_string(key)
                .and_then(|id| containers.iter().find(|c| c.0 == id).map(|c| c.0))
                .or_else(|| containers.first().map(|c| c.0))
                .unwrap_or("")
        };
        let panel_container = pick("layout.panelContainer", cx);
        let menu_bar = title_bar::MenuBar::new(window, cx);
        Self {
            focus: cx.focus_handle(),
            panel_visible: storage::get_bool("layout.panelVisible", false),
            panel_maximized: false,
            status_bar_visible: crate::platform::configuration::get_bool(
                cx,
                "workbench.statusBar.visible",
            ),
            panel_container,
            panel_height: storage::get_f32("layout.panelHeight", 250.),
            groups: vec![EditorGroup::default()],
            active_group: 0,
            quick_input: None,
            dragging: None,
            editor_area: Rc::default(),
            menu_bar,
            hosts: HashMap::new(),
            command_center: Rc::new(std::cell::Cell::new(None)),
        }
    }

    /// Writes the layout to per-user storage.
    pub fn save_layout(&self) {
        storage::set_all([
            ("layout.panelVisible", self.panel_visible.into()),
            ("layout.panelContainer", self.panel_container.into()),
            ("layout.panelHeight", f64::from(self.panel_height).into()),
        ]);
    }

    pub fn show_panel_container(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.panel_container = id;
        self.panel_visible = true;
        self.save_layout();
        cx.notify();
    }

    /// The view that draws `render`, created once per key.
    pub fn host(
        &mut self,
        key: &str,
        render: contributions::RenderView,
        cx: &mut Context<Self>,
    ) -> AnyView {
        if let Some(view) = self.hosts.get(key) {
            return view.clone();
        }
        let view: AnyView = cx.new(|_| Host { render }).into();
        self.hosts.insert(key.to_owned(), view.clone());
        view
    }

    /// Moves the sash right of group `i` to `x`: the two groups beside it share their width anew, the others keep
    /// theirs; neither gets narrower than 120px (VS Code's editor minimum is about that).
    fn resize_groups(&mut self, i: usize, x: f32) {
        let Some(area) = self.editor_area.get() else {
            return;
        };
        if i + 1 >= self.groups.len() {
            return;
        }
        let sizes: Vec<f32> = self.groups.iter().map(|g| g.size).collect();
        let (left, right) =
            split_at(&sizes, i, f32::from(area.origin.x), f32::from(area.size.width), x);
        self.groups[i].size = left;
        self.groups[i + 1].size = right;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sash) = self.dragging else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = None;
            self.save_layout();
            cx.notify();
            return;
        }
        match sash {
            Sash::Panel => {
                let height = f32::from(window.viewport_size().height);
                let h = height - STATUS_BAR_HEIGHT - f32::from(event.position.y);
                self.panel_height = h.clamp(77., height - 200.);
                self.panel_maximized = false;
            }
            Sash::EditorGroup(i) => self.resize_groups(i, f32::from(event.position.x)),
        }
        cx.notify();
    }
}

impl Focusable for Workbench {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dragging = self.dragging;
        let mut main = div().flex_1().flex().flex_col().min_w_0().min_h_0();
        if !(self.panel_visible && self.panel_maximized) {
            main = main.child(parts::editor_area(self, window, cx));
        }
        if self.panel_visible {
            if !self.panel_maximized {
                main = main.child(parts::sash(Sash::Panel, dragging, cx));
            }
            main = main.child(parts::panel(self, window, cx));
        }

        div()
            .id("workbench")
            .key_context("Workbench")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, action: &RunCommand, window, cx| {
                commands::execute_with(action.id.clone(), action.arg.clone(), window, cx);
            }))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.dragging.take().is_some() {
                        this.save_layout();
                        cx.notify();
                    }
                }),
            )
            .when(matches!(dragging, Some(Sash::EditorGroup(_))), |d| d.cursor_col_resize())
            .when(dragging == Some(Sash::Panel), |d| d.cursor_row_resize())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::editor_bg())
            .text_color(theme::foreground())
            .font_family(theme::UI_FONT)
            .text_size(px(13.))
            .child(title_bar::render(self, window, cx))
            .child(main)
            .when(self.status_bar_visible, |d| {
                d.child(self.host(
                    "status-bar",
                    Rc::new(|_, cx| parts::status_bar(cx).into_any_element()),
                    cx,
                ))
            })
            .children(notifications::render(self.status_bar_visible, cx))
            .when_some(self.quick_input.as_ref(), |d, q| {
                d.child(q.render(self.command_center.get(), window, cx))
            })
            .into_any_element()
    }
}

/// Opens the workbench window; `on_ready` runs once it is open (the startup editor).
pub fn open_window(cx: &mut App, on_ready: impl FnOnce(&mut Window, &mut App) + 'static) {
    use gpui_kit::{Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, size};
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("PS2Online".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        },
        cx,
        |window, cx| {
            let view = cx.new(|cx| Workbench::new(window, cx));
            let focus = view.read(cx).focus.clone();
            focus.focus(window, cx);
            window.defer(cx, on_ready);
            // Closed from outside its own buttons (the taskbar, Alt+F4 in Windows' menu): the same questions.
            window.on_window_should_close(cx, |window, cx| {
                window.defer(cx, editors::close_window);
                false
            });
            view
        },
    )
    .detach_and_log_err(cx);
}

/// The new sizes of groups `i` and `i + 1` (of `sizes`, laid out across `width` px from `left`) with the sash
/// between them at `x`, each at least 120px wide (half their width, when they have less).
fn split_at(sizes: &[f32], i: usize, left: f32, width: f32, x: f32) -> (f32, f32) {
    let total: f32 = sizes.iter().sum();
    let start = left + sizes[..i].iter().sum::<f32>() / total * width;
    let pair = sizes[i] + sizes[i + 1];
    let pair_px = pair / total * width;
    let min = 120f32.min(pair_px / 2.);
    let at = (x - start).clamp(min, pair_px - min);
    let l = pair * at / pair_px;
    (l, pair - l)
}

#[cfg(test)]
mod tests {
    use super::split_at;

    #[test]
    fn the_sash_between_groups_shares_their_width_and_keeps_a_minimum() {
        // Two equal groups across 1000px from x=100: the sash dragged to x=800 gives 700px and 300px.
        let (l, r) = split_at(&[1., 1.], 0, 100., 1000., 800.);
        assert!((l - 1.4).abs() < 1e-5 && (r - 0.6).abs() < 1e-5);
        // Past the edge, the right group keeps 120px.
        let (l, r) = split_at(&[1., 1.], 0, 100., 1000., 2000.);
        assert!((r * 500. - 120.).abs() < 1e-3 && (l + r - 2.).abs() < 1e-5);
        // The middle sash of three leaves the first group alone.
        let (l, r) = split_at(&[1., 1., 1.], 1, 0., 900., 450.);
        assert!((l - 0.5).abs() < 1e-5 && (r - 1.5).abs() < 1e-5);
    }
}
