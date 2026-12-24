//! The editor service: editors open as tabs in editor groups side by side;
//! opening an input that is open focuses its tab; Split Editor shows the active editor in a new group to the
//! right (the same editor, so edits show in both); closing a dirty editor asks to save first, unless another
//! group still shows it; a group whose last editor closes goes away, as VS Code's do.

use gpui_kit::{App, PromptLevel, Window};

use super::{Workbench, read, update};
use crate::platform::contributions::{self, EditorInput, EditorInstance};

pub struct OpenEditor {
    pub input: EditorInput,
    pub instance: EditorInstance,
    /// A preview tab (italic) is replaced by the next preview; editing or double-clicking keeps it.
    pub pinned: bool,
}

impl OpenEditor {
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.instance.is_dirty.as_ref().is_some_and(|d| d(cx))
    }
}

pub struct EditorGroup<E = OpenEditor> {
    pub editors: Vec<E>,
    pub active: Option<usize>,
    /// Its share of the editor area's width (the sash between groups moves it); new groups get 1.
    pub size: f32,
    /// Where its tabs are scrolled to, and the active tab and how many there were when it was last brought into view.
    pub tabs: gpui_kit::ScrollHandle,
    pub revealed: std::cell::Cell<Option<(usize, usize)>>,
}

impl<E> Default for EditorGroup<E> {
    fn default() -> Self {
        Self {
            editors: Vec::new(),
            active: None,
            size: 1.,
            tabs: Default::default(),
            revealed: Default::default(),
        }
    }
}

impl<E> EditorGroup<E> {
    pub fn active_editor(&self) -> Option<&E> {
        self.active.and_then(|ix| self.editors.get(ix))
    }
}

impl Workbench {
    pub fn group(&self) -> &EditorGroup {
        &self.groups[self.active_group]
    }

    /// The active group's active editor.
    pub fn active_editor(&self) -> Option<&OpenEditor> {
        self.group().active_editor()
    }

    pub fn all_editors(&self) -> impl Iterator<Item = &OpenEditor> {
        self.groups.iter().flat_map(|g| g.editors.iter())
    }
}

fn same(a: &EditorInput, b: &EditorInput) -> bool {
    a.type_id == b.type_id && a.resource == b.resource
}

/// Opens `input` in a tab of the active group (or focuses its open tab there). A preview (`pinned: false`) takes
/// the place of the group's preview tab.
pub fn open_editor(input: EditorInput, pinned: bool, window: &mut Window, cx: &mut App) {
    if let Some(host) = crate::platform::host::get(cx) {
        return (host.open_editor)(input, pinned, window, cx);
    }
    let existing =
        read(cx, |wb, _| wb.group().editors.iter().position(|e| same(&e.input, &input))).flatten();
    if let Some(ix) = existing {
        update(cx, |wb, cx| {
            let g = wb.active_group;
            wb.groups[g].active = Some(ix);
            if pinned {
                wb.groups[g].editors[ix].pinned = true;
            }
            cx.notify();
        });
        focus_active(window, cx);
        update_title(window, cx);
        return;
    }
    // The same input open in another group shares that editor (one buffer, one dirty state), as a split does.
    let shared = read(cx, |wb, _| {
        wb.all_editors().find(|e| same(&e.input, &input)).map(|e| e.instance.clone())
    })
    .flatten();
    let instance = match shared {
        Some(instance) => instance,
        None => {
            let Some(create) = contributions::editor_type(cx, input.type_id) else {
                crate::platform::output::log(
                    cx,
                    format!("[warning] no editor for '{}'", input.type_id),
                );
                return;
            };
            create(&input, window, cx)
        }
    };
    update(cx, |wb, cx| {
        let group = &mut wb.groups[wb.active_group];
        let preview = if pinned { None } else { group.editors.iter().position(|e| !e.pinned) };
        let editor = OpenEditor { input, instance, pinned };
        let ix = match preview {
            Some(ix) => {
                group.editors[ix] = editor;
                ix
            }
            None => {
                let at = group.active.map(|a| a + 1).unwrap_or(group.editors.len());
                group.editors.insert(at, editor);
                at
            }
        };
        group.active = Some(ix);
        cx.notify();
    });
    focus_active(window, cx);
    update_title(window, cx);
}

/// Split Editor (Ctrl+\): the active editor, also in a new group to the right of the active one.
pub fn split_editor(window: &mut Window, cx: &mut App) {
    update(cx, |wb, cx| {
        let Some(e) = wb.active_editor() else { return };
        let copy =
            OpenEditor { input: e.input.clone(), instance: e.instance.clone(), pinned: true };
        // The new group takes half of the one split, as VS Code's.
        let half = wb.groups[wb.active_group].size / 2.;
        wb.groups[wb.active_group].size = half;
        let at = wb.active_group + 1;
        wb.groups.insert(
            at,
            EditorGroup { editors: vec![copy], active: Some(0), size: half, ..Default::default() },
        );
        wb.active_group = at;
        cx.notify();
    });
    focus_active(window, cx);
}

pub fn focus_group(group: usize, window: &mut Window, cx: &mut App) {
    update(cx, |wb, cx| {
        if group < wb.groups.len() {
            wb.active_group = group;
            cx.notify();
        }
    });
    focus_active(window, cx);
    update_title(window, cx);
}

pub fn group_count(cx: &App) -> usize {
    read(cx, |wb, _| wb.groups.len()).unwrap_or(1)
}

/// Moves keyboard focus into the active editor (its text, for a text editor).
pub fn focus_active(window: &mut Window, cx: &mut App) {
    let focus =
        read(cx, |wb, _| wb.active_editor().and_then(|e| e.instance.focus.clone())).flatten();
    match focus {
        Some(focus) => window.defer(cx, move |window, cx| focus(window, cx)),
        // An editor that takes no keyboard (Welcome): the workbench keeps it, so its shortcuts still work.
        None => {
            if let Some(handle) = read(cx, |wb, _| wb.focus.clone()) {
                window.defer(cx, move |window, cx| handle.focus(window, cx));
            }
        }
    }
}

/// The window title follows the active editor ("M51.ZDB - PS2Online"), as VS Code's does.
pub fn update_title(window: &mut Window, cx: &mut App) {
    let title = read(cx, |wb, cx| {
        wb.active_editor().map(|e| {
            format!("{}{} - PS2Online", if e.is_dirty(cx) { "● " } else { "" }, e.input.title)
        })
    })
    .flatten()
    .unwrap_or_else(|| "PS2Online".into());
    window.set_window_title(&title);
}

pub fn has_active_editor(cx: &App) -> bool {
    read(cx, |wb, _| wb.active_editor().is_some()).unwrap_or(false)
}

/// The active group's editors (Next/Previous Editor cycle these).
pub fn group_editor_count(cx: &App) -> usize {
    read(cx, |wb, _| wb.group().editors.len()).unwrap_or(0)
}

/// Closes the tab at `ix` of `group`. A dirty editor asks Save / Don't Save / Cancel first, as VS Code does,
/// unless another group still shows it.
pub fn close_editor(group: usize, ix: usize, window: &mut Window, cx: &mut App) {
    let input =
        read(cx, |wb, _| Some(wb.groups.get(group)?.editors.get(ix)?.input.clone())).flatten();
    if let Some(input) = input {
        close_each(vec![(group, input)], window, cx);
    }
}

/// Where an editor is now: in `group` when it still is there, else in any (tabs move while a question is open).
fn position(group: usize, input: &EditorInput, cx: &App) -> Option<(usize, usize)> {
    read(cx, |wb, _| {
        let place = |g: usize| {
            let editors = &wb.groups.get(g)?.editors;
            Some((g, editors.iter().position(|e| same(&e.input, input))?))
        };
        place(group).or_else(|| (0..wb.groups.len()).find_map(place))
    })
    .flatten()
}

/// Whether closing the tab would lose edits: it is dirty, and no other group shows it.
fn loses_edits(group: usize, ix: usize, cx: &App) -> bool {
    read(cx, |wb, cx| {
        let Some(e) = wb.groups.get(group).and_then(|g| g.editors.get(ix)) else {
            return false;
        };
        let shown = wb.all_editors().filter(|o| same(&o.input, &e.input));
        e.is_dirty(cx) && shown.count() == 1
    })
    .unwrap_or(false)
}

/// Closes the editors, those with nothing to lose at once, then asks about the others one after another. Cancel (or
/// a save that did not happen) leaves the rest open.
fn close_each(list: Vec<(usize, EditorInput)>, window: &mut Window, cx: &mut App) {
    let mut asking = Vec::new();
    for (group, input) in list {
        match position(group, &input, cx) {
            Some((g, ix)) if loses_edits(g, ix, cx) => asking.push((group, input)),
            Some((g, ix)) => remove(g, ix, window, cx),
            None => {}
        }
    }
    if asking.is_empty() {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            for (group, input) in asking {
                let answer = cx.update(|window, cx| {
                    let (g, ix) = position(group, &input, cx)?;
                    if !loses_edits(g, ix, cx) {
                        remove(g, ix, window, cx);
                        return None;
                    }
                    activate(g, ix, window, cx);
                    Some(crate::platform::dialogs::prompt(
                        window,
                        cx,
                        PromptLevel::Warning,
                        &format!("Do you want to save the changes you made to {}?", input.title),
                        Some("Your changes will be lost if you don't save them."),
                        &["Save", "Don't Save", "Cancel"],
                    ))
                });
                let Ok(answer) = answer else { return };
                let Some(answer) = answer else { continue };
                let choice = answer.await;
                let go_on = cx.update(|window, cx| {
                    if !matches!(choice, Ok(0 | 1)) {
                        return false;
                    }
                    let Some((g, ix)) = position(group, &input, cx) else {
                        return true;
                    };
                    if choice == Ok(0) {
                        let save = read(cx, |wb, _| wb.groups[g].editors[ix].instance.save.clone());
                        if let Some(save) = save.flatten() {
                            save(window, cx);
                        }
                        // Save As is asking where, or it could not be saved.
                        if loses_edits(g, ix, cx) {
                            return false;
                        }
                    }
                    remove(g, ix, window, cx);
                    true
                });
                if !go_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
}

/// Set while Close Window asks or waits, so closing again does not ask twice.
#[derive(Default)]
struct ClosingWindow(bool);

impl gpui_kit::Global for ClosingWindow {}

/// Closes the window (its close button, Alt+F4, the taskbar): asks about unsaved edits first, then lets the features
/// finish what must not be cut short.
pub fn close_window(window: &mut Window, cx: &mut App) {
    if std::mem::replace(&mut cx.default_global::<ClosingWindow>().0, true) {
        return;
    }
    let mut unsaved: Vec<String> = Vec::new();
    read(cx, |wb, cx| {
        for e in wb.all_editors().filter(|e| e.is_dirty(cx)) {
            let title = e.input.title.to_string();
            if !unsaved.contains(&title) {
                unsaved.push(title);
            }
        }
    });
    if unsaved.is_empty() {
        window.remove_window();
        return;
    }
    let (message, save) = match &unsaved[..] {
        [one] => (format!("Do you want to save the changes you made to {one}?"), "Save"),
        _ => (
            format!("Do you want to save the changes to the following {} files?", unsaved.len()),
            "Save All",
        ),
    };
    let lost = "Your changes will be lost if you don't save them.";
    let detail = match unsaved.len() {
        1 => lost.to_owned(),
        _ => format!("{}\n\n{lost}", unsaved.join("\n")),
    };
    let answer = crate::platform::dialogs::prompt(
        window,
        cx,
        PromptLevel::Warning,
        &message,
        Some(&detail),
        &[save, "Don't Save", "Cancel"],
    );
    window
        .spawn(cx, async move |cx| {
            let choice = answer.await;
            let _ = cx.update(|window, cx| {
                if choice == Ok(0) {
                    save_all(window, cx);
                }
                // A file still unsaved (Save As is asking where, or it failed) keeps the window open.
                if choice == Ok(1) || (choice == Ok(0) && !any_dirty(cx)) {
                    window.remove_window();
                } else {
                    cx.default_global::<ClosingWindow>().0 = false;
                }
            });
        })
        .detach();
}

/// The tabs closed last, for Reopen Closed Editor: the group and place each was in.
#[derive(Default)]
struct Closed(Vec<(usize, usize, EditorInput)>);

impl gpui_kit::Global for Closed {}

/// As many as VS Code keeps.
const MOST_CLOSED: usize = 20;

impl Closed {
    fn add(&mut self, group: usize, ix: usize, input: EditorInput) {
        self.0.retain(|(_, _, i)| !same(i, &input));
        self.0.push((group, ix, input));
        if self.0.len() > MOST_CLOSED {
            self.0.remove(0);
        }
    }
}

pub fn can_reopen(cx: &App) -> bool {
    cx.try_global::<Closed>().is_some_and(|c| !c.0.is_empty())
}

/// Opens the tab closed last again, where it was (Ctrl+Shift+T).
pub fn reopen_closed(window: &mut Window, cx: &mut App) {
    // One opened again since by other means is not what was meant.
    let last = loop {
        let Some(last) = cx.default_global::<Closed>().0.pop() else {
            return;
        };
        if position(last.0, &last.2, cx).is_none() {
            break last;
        }
    };
    let (group, ix, input) = last;
    update(cx, |wb, _| {
        wb.active_group = group.min(wb.groups.len() - 1);
    });
    open_editor(input.clone(), true, window, cx);
    if let Some((g, at)) = position(group, &input, cx) {
        // `before` counts with the tab still at its old place.
        let before = if at < ix { ix + 1 } else { ix };
        move_editor(g, at, g, Some(before), window, cx);
    }
}

fn remove(group: usize, ix: usize, window: &mut Window, cx: &mut App) {
    let closed = read(cx, |wb, _| Some(wb.groups.get(group)?.editors.get(ix)?.input.clone()));
    if let Some(input) = closed.flatten() {
        cx.default_global::<Closed>().add(group, ix, input);
    }
    update(cx, |wb, cx| {
        let Some(g) = wb.groups.get_mut(group) else {
            return;
        };
        if ix >= g.editors.len() {
            return;
        }
        g.editors.remove(ix);
        g.active = match g.active {
            _ if g.editors.is_empty() => None,
            Some(a) if a > ix => Some(a - 1),
            Some(a) if a == ix => Some(a.min(g.editors.len() - 1)),
            other => other,
        };
        // An emptied group goes away (while another remains), as VS Code's `closeEmptyGroups`.
        if g.editors.is_empty() && wb.groups.len() > 1 {
            // Its width goes to the group beside it, so the others keep theirs.
            let size = wb.groups.remove(group).size;
            let neighbour = group.min(wb.groups.len() - 1);
            wb.groups[neighbour].size += size;
            if wb.active_group >= group && wb.active_group > 0 {
                wb.active_group -= 1;
            }
        }
        cx.notify();
    });
    focus_active(window, cx);
    update_title(window, cx);
}

/// Moves the tab at `ix` of `from` to `to`, before the tab at `before` (at the end when `None`), as dragging a tab
/// does. When `to` already has the same input, that tab is kept and focused and the dragged one goes. A group left
/// empty goes away, as when its last tab closes.
pub fn move_editor(
    from: usize,
    ix: usize,
    to: usize,
    before: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    update(cx, |wb, cx| {
        let at = (from, ix, to, before);
        if moved(&mut wb.groups, &mut wb.active_group, at, |a, b| same(&a.input, &b.input)) {
            cx.notify();
        }
    });
    focus_active(window, cx);
    update_title(window, cx);
}

/// [`move_editor`] on the groups themselves. False when nothing moved.
fn moved<E>(
    groups: &mut Vec<EditorGroup<E>>,
    active_group: &mut usize,
    (from, ix, to, before): (usize, usize, usize, Option<usize>),
    same: impl Fn(&E, &E) -> bool,
) -> bool {
    if from >= groups.len() || to >= groups.len() || ix >= groups[from].editors.len() {
        return false;
    }
    if from == to {
        let g = &mut groups[from];
        let mut at = before.unwrap_or(g.editors.len()).min(g.editors.len());
        if at == ix || at == ix + 1 {
            g.active = Some(ix);
            *active_group = from;
            return true;
        }
        let editor = g.editors.remove(ix);
        if at > ix {
            at -= 1;
        }
        g.editors.insert(at, editor);
        g.active = Some(at);
        *active_group = from;
        return true;
    }
    let editor = groups[from].editors.remove(ix);
    let source = &mut groups[from];
    source.active = match source.active {
        _ if source.editors.is_empty() => None,
        Some(a) if a > ix => Some(a - 1),
        Some(a) if a == ix => Some(a.min(source.editors.len() - 1)),
        other => other,
    };
    let target = &mut groups[to];
    let at = match target.editors.iter().position(|e| same(e, &editor)) {
        Some(open) => open,
        None => {
            let at = before.unwrap_or(target.editors.len()).min(target.editors.len());
            target.editors.insert(at, editor);
            at
        }
    };
    target.active = Some(at);
    let mut to = to;
    if groups[from].editors.is_empty() && groups.len() > 1 {
        // Its width goes to the group that took its tab, so the others keep theirs.
        let size = groups.remove(from).size;
        if to > from {
            to -= 1;
        }
        groups[to].size += size;
    }
    *active_group = to;
    true
}

pub fn close_active_editor(window: &mut Window, cx: &mut App) {
    if let Some((g, ix)) =
        read(cx, |wb, _| wb.group().active.map(|ix| (wb.active_group, ix))).flatten()
    {
        close_editor(g, ix, window, cx);
    }
}

/// Closes the active group's editors (and so the group, when another remains).
pub fn close_group(window: &mut Window, cx: &mut App) {
    let list = read(cx, |wb, _| {
        let g = wb.active_group;
        let editors = wb.group().editors.iter().rev();
        editors.map(|e| (g, e.input.clone())).collect()
    });
    close_each(list.unwrap_or_default(), window, cx);
}

/// Closes every editor in every group (right to left: a group that goes away moves only those already closed).
pub fn close_all_editors(window: &mut Window, cx: &mut App) {
    let list = read(cx, |wb, _| {
        let groups = wb.groups.iter().enumerate().rev();
        groups
            .flat_map(|(g, group)| group.editors.iter().rev().map(move |e| (g, e.input.clone())))
            .collect()
    });
    close_each(list.unwrap_or_default(), window, cx);
}

pub fn cycle_editor(delta: isize, window: &mut Window, cx: &mut App) {
    update(cx, |wb: &mut Workbench, cx| {
        let g = &mut wb.groups[wb.active_group];
        let n = g.editors.len() as isize;
        if n == 0 {
            return;
        }
        let cur = g.active.unwrap_or(0) as isize;
        g.active = Some((cur + delta).rem_euclid(n) as usize);
        cx.notify();
    });
    focus_active(window, cx);
    update_title(window, cx);
}

pub fn activate(group: usize, ix: usize, window: &mut Window, cx: &mut App) {
    update(cx, |wb, cx| {
        if let Some(g) = wb.groups.get_mut(group)
            && ix < g.editors.len()
        {
            g.active = Some(ix);
            wb.active_group = group;
            cx.notify();
        }
    });
    focus_active(window, cx);
    update_title(window, cx);
}

pub fn pin(group: usize, ix: usize, cx: &mut App) {
    update(cx, |wb, cx| {
        if let Some(e) = wb.groups.get_mut(group).and_then(|g| g.editors.get_mut(ix)) {
            e.pinned = true;
            cx.notify();
        }
    });
}

/// Saves the active editor (Ctrl+S).
pub fn save_active(window: &mut Window, cx: &mut App) {
    let save = read(cx, |wb, _| wb.active_editor().and_then(|e| e.instance.save.clone())).flatten();
    if let Some(save) = save {
        save(window, cx);
    }
}

pub fn any_dirty(cx: &App) -> bool {
    read(cx, |wb, cx| wb.all_editors().any(|e| e.is_dirty(cx))).unwrap_or(false)
}

/// Saves each dirty editor once (a split shows one editor in two groups).
pub fn save_all(window: &mut Window, cx: &mut App) {
    let saves: Vec<_> = read(cx, |wb, cx| {
        let mut seen = Vec::new();
        wb.all_editors()
            .filter(|e| e.is_dirty(cx))
            .filter(|e| {
                let key = (e.input.type_id, e.input.resource.clone());
                let new = !seen.contains(&key);
                seen.push(key);
                new
            })
            .filter_map(|e| e.instance.save.clone())
            .collect()
    })
    .unwrap_or_default();
    for save in saves {
        save(window, cx);
    }
}

/// Is the active editor's input this one.
pub fn is_active_resource(cx: &App, resource: &str) -> bool {
    read(cx, |wb, _| wb.active_editor().is_some_and(|e| e.input.resource == resource))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups(tabs: &[&[&'static str]]) -> Vec<EditorGroup<&'static str>> {
        tabs.iter()
            .map(|t| EditorGroup {
                editors: t.to_vec(),
                active: Some(0),
                size: 1.,
                ..Default::default()
            })
            .collect()
    }

    fn tabs(groups: &[EditorGroup<&'static str>]) -> Vec<Vec<&'static str>> {
        groups.iter().map(|g| g.editors.clone()).collect()
    }

    #[test]
    fn a_tab_dragged_to_another_group_moves_there() {
        let mut g = groups(&[&["game", "controller"], &["disassembly"]]);
        let mut active = 0;
        assert!(moved(&mut g, &mut active, (0, 1, 1, None), |a, b| a == b));
        assert_eq!(tabs(&g), [vec!["game"], vec!["disassembly", "controller"]]);
        assert_eq!((active, g[1].active), (1, Some(1)));
        assert!(moved(&mut g, &mut active, (1, 1, 1, Some(0)), |a, b| a == b));
        assert_eq!(tabs(&g), [vec!["game"], vec!["controller", "disassembly"]]);
    }

    #[test]
    fn a_group_emptied_by_a_drag_goes_and_gives_its_width_away() {
        let mut g = groups(&[&["game"], &["controller"]]);
        g[0].size = 0.7;
        g[1].size = 0.3;
        let mut active = 0;
        assert!(moved(&mut g, &mut active, (0, 0, 1, Some(0)), |a, b| a == b));
        assert_eq!(tabs(&g), [vec!["game", "controller"]]);
        assert_eq!(active, 0);
        assert!((g[0].size - 1.).abs() < 1e-6);
    }

    #[test]
    fn remembers_the_tabs_closed_last() {
        let input = |resource: String| EditorInput {
            type_id: "text",
            title: resource.rsplit('/').next().unwrap_or("").to_owned().into(),
            resource: resource.into(),
            description: None,
            icon: crate::base::icons::FILE,
        };
        let mut closed = Closed::default();
        for i in 0..30 {
            closed.add(0, i, input(format!("c:/file-{i}")));
        }
        closed.add(0, 0, input("Untitled-1".into()));
        closed.add(1, 0, input("c:/file-20".into()));
        assert_eq!(closed.0.len(), MOST_CLOSED);
        let last = closed.0.pop().unwrap();
        assert_eq!((last.0, last.2.resource.as_ref()), (1, "c:/file-20"));
        assert!(closed.0.iter().all(|c| c.2.resource != "c:/file-20"));
    }

    #[test]
    fn a_tab_already_open_in_the_target_is_focused_there() {
        let mut g = groups(&[&["game", "memory"], &["memory", "regs"]]);
        g[1].active = Some(1);
        let mut active = 0;
        assert!(moved(&mut g, &mut active, (0, 1, 1, None), |a, b| a == b));
        assert_eq!(tabs(&g), [vec!["game"], vec!["memory", "regs"]]);
        assert_eq!((active, g[1].active), (1, Some(0)));
    }
}
