//! The workbench's parts, sized as VS Code's: panel titles 35px, tabs 35px, status bar 22px.

use gpui_kit::{
    AnyElement, AppContext, ClickEvent, Context, Div, ElementId, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, canvas, component::tooltip::Tooltip, div, prelude::FluentBuilder, px,
};

use super::{STATUS_BAR_HEIGHT, Sash, Workbench, editors};
use crate::{
    base::icons::{self, Glyph, icon16},
    platform::{
        commands::{self, RunCommand},
        contributions,
    },
    theme,
};

// ── Sashes ───────────────────────────────────────────────────────────────────

/// A sash: 0px in the layout with a 4px hit area that turns blue while hovered or dragged, as `.sash` in CSS.
pub fn sash(which: Sash, dragging: Option<Sash>, cx: &mut Context<Workbench>) -> impl IntoElement {
    let active = dragging == Some(which);
    let hit = div()
        .id(match which {
            Sash::Panel => ElementId::from("sash-panel"),
            Sash::EditorGroup(i) => ("sash-editor-group", i).into(),
        })
        .absolute()
        .when(active, |d| d.bg(theme::sash_hover()))
        .hover(|s| s.bg(theme::sash_hover()))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.dragging = Some(which);
                cx.notify();
            }),
        )
        // A double-click on the sash between groups makes the two the same width, as VS Code's.
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            if let Sash::EditorGroup(i) = which
                && event.click_count() >= 2
                && i + 1 < this.groups.len()
            {
                let half = (this.groups[i].size + this.groups[i + 1].size) / 2.;
                this.groups[i].size = half;
                this.groups[i + 1].size = half;
                cx.notify();
            }
        }));
    match which {
        Sash::EditorGroup(_) => div()
            .relative()
            .w(px(1.))
            .flex_shrink_0()
            .bg(theme::editor_group_border())
            .child(hit.top_0().bottom_0().left(px(-2.)).w(px(4.)).cursor_col_resize()),
        Sash::Panel => div()
            .relative()
            .h(px(0.))
            .flex_shrink_0()
            .child(hit.left_0().right_0().top(px(-2.)).h(px(4.)).cursor_row_resize()),
    }
}

/// A sash between the panes of one page: `vertical` between left and right, else between top and bottom. The page
/// follows the pointer from `on_down` on, and puts the size back on a double-click.
pub fn page_sash(
    id: &'static str,
    vertical: bool,
    active: bool,
    on_down: impl Fn(&gpui_kit::MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let hit = div()
        .id(id)
        .absolute()
        .when(active, |d| d.bg(theme::sash_hover()))
        .hover(|s| s.bg(theme::sash_hover()))
        .on_mouse_down(MouseButton::Left, on_down);
    let line = div().relative().flex_shrink_0().bg(theme::side_bar_border());
    if vertical {
        line.w(px(1.)).child(hit.top_0().bottom_0().left(px(-2.)).w(px(4.)).cursor_col_resize())
    } else {
        line.h(px(1.)).child(hit.left_0().right_0().top(px(-2.)).h(px(4.)).cursor_row_resize())
    }
}

// ── Editor area ──────────────────────────────────────────────────────────────

pub fn editor_area(
    wb: &mut Workbench,
    _: &mut Window,
    cx: &mut Context<Workbench>,
) -> impl IntoElement {
    let dragging = wb.dragging;
    let mut groups = Vec::new();
    for g in 0..wb.groups.len() {
        if g > 0 {
            groups.push(sash(Sash::EditorGroup(g - 1), dragging, cx).into_any_element());
        }
        groups.push(editor_group(wb, g, cx).into_any_element());
    }
    let bounds = wb.editor_area.clone();
    div()
        .relative()
        .flex_1()
        .flex()
        .min_h_0()
        .min_w_0()
        .bg(theme::editor_bg())
        .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
        .children(groups)
}

/// A tab being dragged: where it came from, and what the drag shows.
#[derive(Clone)]
pub struct DraggedTab {
    group: usize,
    ix: usize,
    title: SharedString,
    icon: Glyph,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(35.))
            .px(px(10.))
            .bg(theme::editor_bg())
            .border_1()
            .border_color(theme::tabs_border())
            .opacity(0.9)
            .text_color(theme::tab_active_fg())
            .font_family(theme::UI_FONT)
            .text_size(px(13.))
            .child(icon16(self.icon).text_color(theme::tab_active_fg()))
            .child(self.title.clone())
    }
}

/// One editor group: its tabs, the group's actions (Split Editor Right, Close All) and the active editor.
fn editor_group(wb: &Workbench, g: usize, cx: &mut Context<Workbench>) -> impl IntoElement {
    let group = &wb.groups[g];
    let focused_group = wb.active_group == g;
    // A tab shows its description (the folder) only when another tab has the same title, as VS Code's.
    let clash =
        |title: &SharedString| group.editors.iter().filter(|e| &e.input.title == title).count() > 1;
    // A tab that came forward is scrolled into view; the wheel may then scroll it away.
    let front = group.active.map(|ix| (ix, group.editors.len()));
    if group.revealed.replace(front) != front
        && let Some((ix, _)) = front
    {
        group.tabs.scroll_to_item(ix);
    }
    let tabs = div()
        .id(("tabs", g))
        .flex_1()
        .flex()
        .overflow_x_scroll()
        .track_scroll(&group.tabs)
        // Dropped on the tab bar past the last tab, at the end of this group.
        .drag_over::<DraggedTab>(|s, _, _, _| s.bg(theme::editor_group_drop_bg()))
        .on_drop(move |tab: &DraggedTab, window, cx| {
            cx.stop_propagation();
            editors::move_editor(tab.group, tab.ix, g, None, window, cx);
        })
        .children(
            group
                .editors
                .iter()
                .enumerate()
                .map(|(ix, editor)| {
                    let description =
                        editor.input.description.clone().filter(|_| clash(&editor.input.title));
                    let active = group.active == Some(ix);
                    let dirty = editor.is_dirty(cx);
                    let hover_group: SharedString = format!("tab-{g}-{ix}").into();
                    let close_group: SharedString = format!("tab-close-{g}-{ix}").into();
                    let fg = if active { theme::tab_active_fg() } else { theme::tab_inactive_fg() };
                    div()
                        .id(SharedString::from(format!("tab-{g}-{ix}")))
                        .group(hover_group.clone())
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .h(px(35.))
                        .pl(px(10.))
                        .pr(px(4.))
                        .border_r_1()
                        .border_color(theme::tabs_border())
                        .bg(if active { theme::editor_bg() } else { theme::tabs_bg() })
                        .text_color(fg)
                        .hover(|s| s.bg(theme::editor_bg()))
                        .when(active, |d| {
                            // Blue on the focused group's active tab, grey on another group's (tab.unfocusedActiveBorderTop).
                            let top = if focused_group {
                                theme::tab_active_border_top()
                            } else {
                                theme::tabs_border()
                            };
                            d.child(div().absolute().left_0().right_0().top_0().h(px(1.)).bg(top))
                        })
                        .when(!active, |d| d.border_b_1())
                        .child(icon16(editor.input.icon).text_color(fg))
                        .child(
                            div()
                                .when(!editor.pinned, |d| d.italic())
                                .child(editor.input.title.clone()),
                        )
                        .when_some(description, |d, desc| {
                            d.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::description_foreground())
                                    .child(desc),
                            )
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("tab-close-{g}-{ix}")))
                                .group(close_group.clone())
                                .size(px(20.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.))
                                .when(!active && !dirty, |d| {
                                    d.invisible().group_hover(hover_group.clone(), |s| s.visible())
                                })
                                .hover(|s| s.bg(theme::toolbar_hover()))
                                .map(|d| {
                                    // A dirty tab shows a dot that turns into the close button on hover, as VS Code's.
                                    if dirty {
                                        d.child(
                                            div()
                                                .relative()
                                                .size(px(16.))
                                                .child(
                                                    icon16(icons::CIRCLE_FILLED)
                                                        .text_color(fg)
                                                        .absolute()
                                                        .group_hover(close_group.clone(), |s| {
                                                            s.invisible()
                                                        }),
                                                )
                                                .child(
                                                    icon16(icons::CLOSE)
                                                        .text_color(fg)
                                                        .absolute()
                                                        .invisible()
                                                        .group_hover(close_group, |s| s.visible()),
                                                ),
                                        )
                                    } else {
                                        d.child(icon16(icons::CLOSE).text_color(fg))
                                    }
                                })
                                // Plain handlers (not the workbench's listeners): the editor service updates the
                                // workbench, which a listener would already be updating.
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    editors::close_editor(g, ix, window, cx);
                                }),
                        )
                        .on_click(move |event: &ClickEvent, window, cx| {
                            if event.click_count() >= 2 {
                                editors::pin(g, ix, cx);
                            }
                            editors::activate(g, ix, window, cx);
                        })
                        .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                            editors::close_editor(g, ix, window, cx)
                        })
                        // Dragged onto another tab, it goes before that one, in that tab's group.
                        .on_drag(
                            DraggedTab {
                                group: g,
                                ix,
                                title: editor.input.title.clone(),
                                icon: editor.input.icon,
                            },
                            |tab, _, _, cx| cx.new(|_| tab.clone()),
                        )
                        .drag_over::<DraggedTab>(|s, _, _, _| s.bg(theme::editor_group_drop_bg()))
                        .on_drop(move |tab: &DraggedTab, window, cx| {
                            cx.stop_propagation();
                            editors::move_editor(tab.group, tab.ix, g, Some(ix), window, cx);
                        })
                })
                .collect::<Vec<_>>(),
        );

    let header = div().h(px(35.)).flex_shrink_0().flex().bg(theme::tabs_bg()).child(tabs).child(
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .pl(px(4.))
            .pr(px(8.))
            .border_b_1()
            .border_color(theme::tabs_border())
            .child(
                action_button(SharedString::from(format!("split-{g}")), icons::SPLIT_HORIZONTAL)
                    .tooltip(command_tooltip("Split Editor Right", "workbench.action.splitEditor"))
                    .on_click(move |_, window, cx| {
                        editors::focus_group(g, window, cx);
                        commands::execute("workbench.action.splitEditor", window, cx)
                    }),
            )
            .child(
                action_button(SharedString::from(format!("close-group-{g}")), icons::CLOSE_ALL)
                    .tooltip(command_tooltip("Close All", "workbench.action.closeEditorsInGroup"))
                    .on_click(move |_, window, cx| {
                        editors::focus_group(g, window, cx);
                        commands::execute("workbench.action.closeEditorsInGroup", window, cx)
                    }),
            ),
    );

    let body: AnyElement = match group.active_editor() {
        Some(e) => e.instance.view.clone().into_any_element(),
        None => watermark().into_any_element(),
    };

    div()
        .id(("editor-group", g))
        // A group draws inside its own share of the editor area (a wide hex view does not spill into the next).
        .overflow_hidden()
        .flex_1()
        .flex_basis(px(0.))
        .map(|mut d| {
            // Its share of the editor area (the sash beside it moves it). Shares are scaled to add up to 1, so the
            // groups fill the area whatever is left after one closes (shares under 1 in all leave space empty).
            let total: f32 = wb.groups.iter().map(|g| g.size).sum();
            d.style().flex_grow = Some(if total > 0. { group.size / total } else { 1. });
            d
        })
        .min_w_0()
        .flex()
        .flex_col()
        .min_h_0()
        // A click anywhere in a group makes it the active one.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                if this.active_group != g && g < this.groups.len() {
                    this.active_group = g;
                    cx.notify();
                }
            }),
        )
        .when(!group.editors.is_empty(), |d| d.child(header))
        .child(
            div()
                .id(("editor-group-body", g))
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(body)
                // Dropped on a group's editor, at the end of its tabs; the overlay shows where while dragging.
                .child(
                    div()
                        .id(("editor-group-drop", g))
                        .absolute()
                        .size_full()
                        .drag_over::<DraggedTab>(|s, _, _, _| s.bg(theme::editor_group_drop_bg()))
                        .on_drop(move |tab: &DraggedTab, window, cx| {
                            editors::move_editor(tab.group, tab.ix, g, None, window, cx);
                        }),
                ),
        )
}

/// The empty editor area: the logo letterpress and the main shortcuts (`.watermark`).
fn watermark() -> impl IntoElement {
    let row = |label: &'static str, keys: &'static str| {
        div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .w(px(160.))
                    .flex()
                    .justify_end()
                    .text_color(theme::description_foreground())
                    .child(label),
            )
            .child(div().w(px(160.)).child(kbd(keys)))
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .child(row("Show All Commands", "Ctrl+Shift+P"))
        .child(row("Go to File", "Ctrl+P"))
        .child(row("Open Folder", "Ctrl+K Ctrl+O"))
        .child(row("Toggle Terminal", "Ctrl+`"))
}

// ── Panel ────────────────────────────────────────────────────────────────────

pub fn panel(wb: &mut Workbench, _: &mut Window, cx: &mut Context<Workbench>) -> impl IntoElement {
    let containers = contributions::containers(cx);
    let tabs =
        containers
            .iter()
            .map(|&(id, title, _)| {
                let checked = wb.panel_container == id;
                div()
                    .id(SharedString::from(format!("panel-tab-{id}")))
                    .relative()
                    .h_full()
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .text_color(if checked {
                        theme::panel_title_active_fg()
                    } else {
                        theme::panel_title_inactive_fg()
                    })
                    .hover(|s| s.text_color(theme::panel_title_active_fg()))
                    .child(title.to_uppercase())
                    .when(checked, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(10.))
                                .right(px(10.))
                                .bottom(px(4.))
                                .h(px(1.))
                                .bg(theme::focus_border()),
                        )
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_panel_container(id, cx)
                    }))
            })
            .collect::<Vec<_>>();

    let views = contributions::views(cx, wb.panel_container);
    let controls = views.first().and_then(|v| {
        v.title_controls.clone().map(|f| wb.host(&format!("{}-controls", v.id), f, cx))
    });
    let actions = views.first().map(|v| v.actions.clone()).unwrap_or_default();
    let body = views.first().map(|v| wb.host(v.id, v.render.clone(), cx));
    let maximized = wb.panel_maximized;

    let title = div()
        .h(px(35.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .px(px(8.))
        .child(div().flex().h_full().items_center().gap(px(4.)).children(tabs))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .children(controls)
                .children(
                    actions
                        .into_iter()
                        .map(|a| {
                            let command = a.command;
                            action_button(
                                SharedString::from(format!("panel-action-{command}")),
                                a.icon,
                            )
                            .tooltip(command_tooltip(a.title, command))
                            .on_click(cx.listener(
                                move |_, _: &ClickEvent, window, cx| {
                                    commands::execute(command, window, cx)
                                },
                            ))
                        })
                        .collect::<Vec<_>>(),
                )
                .child(div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(theme::panel_border()))
                .child(
                    action_button(
                        "max-panel",
                        if maximized { icons::CHEVRON_DOWN } else { icons::CHEVRON_UP },
                    )
                    .tooltip(command_tooltip(
                        if maximized { "Restore Panel Size" } else { "Maximize Panel Size" },
                        "workbench.action.toggleMaximizedPanel",
                    ))
                    .on_click(cx.listener(|_, _: &ClickEvent, window, cx| {
                        commands::execute("workbench.action.toggleMaximizedPanel", window, cx)
                    })),
                )
                .child(
                    action_button("hide-panel", icons::CLOSE)
                        .tooltip(command_tooltip("Hide Panel", "workbench.action.togglePanel"))
                        .on_click(cx.listener(|_, _: &ClickEvent, window, cx| {
                            commands::execute("workbench.action.togglePanel", window, cx)
                        })),
                ),
        );

    div()
        .when(maximized, |d| d.flex_1())
        .when(!maximized, |d| d.h(px(wb.panel_height)).flex_shrink_0())
        .flex()
        .flex_col()
        .bg(theme::panel_bg())
        .border_t_1()
        .border_color(theme::panel_border())
        .child(title)
        .child(div().flex_1().min_h_0().flex().flex_col().children(body))
}

// ── Status bar ───────────────────────────────────────────────────────────────

pub fn status_bar(cx: &mut gpui_kit::App) -> impl IntoElement {
    div()
        .h(px(STATUS_BAR_HEIGHT))
        .flex_shrink_0()
        .flex()
        .justify_end()
        .pr(px(7.))
        .text_size(px(12.))
        .bg(theme::status_bar_bg())
        .border_t_1()
        .border_color(theme::status_bar_border())
        .child(super::notifications::bell(cx))
}

// ── Small shared pieces ──────────────────────────────────────────────────────

/// A hover hint naming a command and its key, as VS Code's ("Toggle Panel Visibility (Ctrl+J)").
pub fn command_tooltip(
    title: impl Into<SharedString>,
    command: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    let title = title.into();
    let command = command.into();
    move |window, cx| {
        Tooltip::new(title.clone())
            .action(&RunCommand::new(command.clone()), None)
            .build(window, cx)
    }
}

pub fn action_button(id: impl Into<SharedString>, glyph: Glyph) -> Stateful<Div> {
    div()
        .id(id.into())
        .size(px(22.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .hover(|s| s.bg(theme::toolbar_hover()))
        .child(icon16(glyph))
}

pub fn primary_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .justify_center()
        .py(px(4.))
        .px(px(11.))
        .rounded(px(2.))
        .bg(theme::button_bg())
        .text_color(theme::button_fg())
        .hover(|s| s.bg(theme::button_hover()))
        .child(label.into())
}

pub fn kbd(keys: impl Into<SharedString>) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(3.))
        .text_size(px(11.))
        .text_color(theme::foreground())
        .bg(theme::keybinding_bg())
        .border_1()
        .border_color(theme::keybinding_border())
        .child(keys.into())
}

pub fn list_row(id: impl Into<ElementId>, selected: bool, focused: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .h(px(22.))
        .flex()
        .items_center()
        .gap(px(6.))
        .pr(px(12.))
        .whitespace_nowrap()
        .when(selected && !focused, |d| d.bg(theme::list_inactive_selection()))
        .when(focused, |d| d.bg(theme::list_active_selection()))
        .hover(|s| s.bg(theme::list_hover()))
}
