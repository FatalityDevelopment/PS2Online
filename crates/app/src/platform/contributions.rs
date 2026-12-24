//! Contribution points: how a feature puts itself into the workbench.
//! - view containers: a panel tab, holding views;
//! - views: what a container shows;
//! - editor types: what an editor tab shows for a given input.
//!
//! The workbench only renders what is registered.

use std::rc::Rc;

use gpui_kit::{AnyElement, AnyView, App, Global, SharedString, Window};

use crate::base::icons::Glyph;

/// A test on the app's state (a view shown only while a folder is open, an editor that is dirty).
pub type Predicate = Rc<dyn Fn(&App) -> bool>;
/// Something to do with the window (save an editor, focus it).
pub type WindowAction = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct ViewContainer {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: Glyph,
    pub order: i32,
}

/// A button in a view's header (Clear Output).
#[derive(Clone)]
pub struct ViewAction {
    pub command: &'static str,
    pub icon: Glyph,
    pub title: &'static str,
}

pub type RenderView = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

pub struct View {
    pub id: &'static str,
    pub container: &'static str,
    pub actions: Vec<ViewAction>,
    pub render: RenderView,
    /// Controls before a panel's actions (the Output channel picker).
    pub title_controls: Option<RenderView>,
}

impl View {
    pub fn new(
        id: &'static str,
        container: &'static str,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self { id, container, actions: Vec::new(), render: Rc::new(render), title_controls: None }
    }

    pub fn action(mut self, command: &'static str, icon: Glyph, title: &'static str) -> Self {
        self.actions.push(ViewAction { command, icon, title });
        self
    }

    pub fn title_controls(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.title_controls = Some(Rc::new(render));
        self
    }
}

/// What an editor tab is: its type picks the editor that shows it, and type + resource identify it (opening the
/// same input again focuses the open tab).
#[derive(Clone, PartialEq, Debug)]
pub struct EditorInput {
    pub type_id: &'static str,
    pub resource: SharedString,
    pub title: SharedString,
    pub icon: Glyph,
    /// Shown dimmed after the title in tabs whose titles clash, and in Open Editors (the folder).
    pub description: Option<SharedString>,
}

/// An editor instance in a tab (shared by the tabs that show it: a split shows one editor in two groups).
#[derive(Clone)]
pub struct EditorInstance {
    pub view: AnyView,
    pub is_dirty: Option<Predicate>,
    /// Saves (Save As for an untitled file).
    pub save: Option<WindowAction>,
    pub focus: Option<WindowAction>,
}

impl EditorInstance {
    pub fn new(view: impl Into<AnyView>) -> Self {
        Self { view: view.into(), is_dirty: None, save: None, focus: None }
    }
}

pub type CreateEditor = Rc<dyn Fn(&EditorInput, &mut Window, &mut App) -> EditorInstance>;

pub struct EditorType {
    pub type_id: &'static str,
    pub create: CreateEditor,
}

#[derive(Default)]
pub struct Contributions {
    pub containers: Vec<ViewContainer>,
    pub views: Vec<Rc<View>>,
    pub editor_types: Vec<EditorType>,
    pub named_editors: Vec<(&'static str, NamedEditor)>,
}

/// The input for a file in an editor that others name by its id.
pub type NamedEditor = Rc<dyn Fn(&std::path::Path) -> EditorInput>;

/// Makes an editor known by `id` (the recent files are kept with it).
pub fn register_named_editor(
    cx: &mut App,
    id: &'static str,
    input: impl Fn(&std::path::Path) -> EditorInput + 'static,
) {
    cx.default_global::<Contributions>().named_editors.push((id, Rc::new(input)));
}

pub fn named_editor(cx: &App, id: &str) -> Option<NamedEditor> {
    let editors = &cx.try_global::<Contributions>()?.named_editors;
    editors.iter().find(|e| e.0 == id).map(|e| e.1.clone())
}

impl Global for Contributions {}

pub fn register_view_container(cx: &mut App, container: ViewContainer) {
    let c = cx.default_global::<Contributions>();
    c.containers.push(container);
    c.containers.sort_by_key(|c| c.order);
}

pub fn register_view(cx: &mut App, view: View) {
    let c = cx.default_global::<Contributions>();
    c.views.push(Rc::new(view));
}

pub fn register_editor_type(
    cx: &mut App,
    type_id: &'static str,
    create: impl Fn(&EditorInput, &mut Window, &mut App) -> EditorInstance + 'static,
) {
    cx.default_global::<Contributions>()
        .editor_types
        .push(EditorType { type_id, create: Rc::new(create) });
}

pub fn containers(cx: &App) -> Vec<(&'static str, &'static str, Glyph)> {
    cx.try_global::<Contributions>()
        .map(|c| c.containers.iter().map(|v| (v.id, v.title, v.icon)).collect())
        .unwrap_or_default()
}

pub fn views(cx: &App, container: &str) -> Vec<Rc<View>> {
    cx.try_global::<Contributions>()
        .map(|c| c.views.iter().filter(|v| v.container == container).cloned().collect())
        .unwrap_or_default()
}

pub fn editor_type(cx: &App, type_id: &str) -> Option<CreateEditor> {
    cx.try_global::<Contributions>()?
        .editor_types
        .iter()
        .find(|t| t.type_id == type_id)
        .map(|t| t.create.clone())
}
