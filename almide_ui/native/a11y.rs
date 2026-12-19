//! `a11y` namespace — docs/abi.md §4.4. almide_ui rebuilds the tree after each
//! layout; the host hands the committed tree to the platform adapter.

#![allow(dead_code)]

use std::cell::RefCell;

#[derive(Clone, Debug)]
pub struct Node {
    pub id: i64,
    pub parent: i64,
    pub role: i64,
    pub rect: (f64, f64, f64, f64),
    pub flags: i64,
    pub label: String,
    pub value: Option<String>,
}

#[derive(Default)]
pub struct Tree {
    pub building: Vec<Node>,
    pub committed: Vec<Node>,
    pub focus: i64,
    pub changed: bool,
}

thread_local! {
    pub static TREE: RefCell<Tree> = RefCell::new(Tree::default());
}

/// Whether anything consumes the tree. Platform adapters (AccessKit, M4)
/// switch this on when an assistive technology connects; until then Almide UI
/// skips building it. `ALMIDE_UI_A11Y=1` forces it (tests, debugging).
pub fn a11y_active() -> i64 {
    let forced = crate::sys::test_flag("A11Y");
    if forced || ACTIVE.with(|a| a.get()) { 1 } else { 0 }
}

thread_local! {
    pub static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn a11y_begin() {
    TREE.with(|t| t.borrow_mut().building.clear());
}

pub fn a11y_node(id: i64, parent: i64, role: i64, x: f64, y: f64, w: f64, h: f64, flags: i64, label_ptr: i64, label_len: i64) {
    let label = crate::sys::string(label_ptr, label_len);
    TREE.with(|t| t.borrow_mut().building.push(Node { id, parent, role, rect: (x, y, w, h), flags, label, value: None }));
}

pub fn a11y_value(id: i64, ptr: i64, len: i64) {
    let v = crate::sys::string(ptr, len);
    TREE.with(|t| {
        if let Some(n) = t.borrow_mut().building.iter_mut().rev().find(|n| n.id == id) {
            n.value = Some(v);
        }
    });
}

/// What a live region of one level reads out (the web keeps page-level
/// regions for it). AccessKit reads live regions from the nodes, which carry
/// the live flags, so a native host keeps nothing.
pub fn a11y_announce(_level: i64, _ptr: i64, _len: i64) {}

thread_local! {
    /// What a program embedded in this window reads out (the playground's
    /// GUI program, whose own tree is not joined to this one): its
    /// a11y_announce texts, polite and assertive.
    static EMBEDDED_LIVE: RefCell<[String; 2]> = RefCell::new([String::new(), String::new()]);
}

/// An embedded program's a11y_announce (level 1 polite, 2 assertive): live
/// nodes under the window carry it, so AccessKit reads it out. "" clears.
pub fn embedded_announce(level: i64, text: String) {
    if !(1..=2).contains(&level) { return }
    let changed = EMBEDDED_LIVE.with(|l| {
        let slot = &mut l.borrow_mut()[(level - 1) as usize];
        if *slot == text { false } else { *slot = text; true }
    });
    if changed { TREE.with(|t| t.borrow_mut().changed = true); }
}

pub fn a11y_commit(focus_id: i64) {
    TREE.with(|t| {
        let mut t = t.borrow_mut();
        t.committed = std::mem::take(&mut t.building);
        t.focus = focus_id;
        t.changed = true;
    });
}

/// Headless tests: `ALMIDE_UI_A11Y_DUMP=<file>` gets the committed tree after
/// every settle, one node per line: role, x, y, w, h, flags, label, value
/// (tab-separated; tabs and newlines in text become spaces).
pub fn dump_if_requested() {
    let Ok(path) = std::env::var("ALMIDE_UI_A11Y_DUMP") else { return };
    let clean = |s: &str| s.replace(['\t', '\n'], " ");
    let text: String = TREE.with(|t| t.borrow().committed.iter().map(|n| format!(
        "{}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{}\t{}\t{}\n",
        n.role, n.rect.0, n.rect.1, n.rect.2, n.rect.3, n.flags, clean(&n.label), clean(n.value.as_deref().unwrap_or(""))
    )).collect());
    let _ = std::fs::write(path, text);
}

// ── AccessKit (windowed hosts) ──
//
// The committed tree as an AccessKit update: a window root with every node
// as a child (the tree is flat, docs/adr/0002). Bounds are physical pixels.

const ROOT: u64 = u64::MAX;

// a11y_node flag bits (docs/abi.md §4.4)
const FOCUSABLE: i64 = 1;
const SELECTED: i64 = 4;
const CHECKED: i64 = 8;
const DISABLED: i64 = 16;
const HAS_POPUP: i64 = 32;
const POPUP_OPEN: i64 = 64;
const CLICKABLE: i64 = 128;
const ADJUSTABLE: i64 = 256;
const CHECKABLE: i64 = 512;
const LIVE_POLITE: i64 = 1024;
const LIVE_ASSERTIVE: i64 = 2048;
const POPUP_LISTBOX: i64 = 4096;
const TEXT: i64 = 8192;
// 16384, more than one line: AccessKit has no attribute for it; role 14 is
// already MultilineTextInput, the only role Almide UI gives it to.

fn role_of(r: i64) -> accesskit::Role {
    use accesskit::Role::*;
    match r { 1 => Window, 3 => Button, 4 => Label, 5 => TextInput, 6 => List, 7 => ListItem, 8 => Tab, 9 => TabList, 10 => Heading, 11 => Link, 12 => CheckBox, 13 => Image, 14 => MultilineTextInput, 15 => Switch, 16 => Slider, 17 => Dialog, 18 => RadioButton, 19 => RadioGroup, 20 => ProgressIndicator, 21 => ComboBox, 22 => ListBox, 23 => ListBoxOption, 24 => Menu, 25 => MenuItem, 26 => Status, 27 => Alert, 28 => Tooltip, _ => GenericContainer }
}

pub fn tree_update(scale: f64, title: &str) -> accesskit::TreeUpdate {
    use accesskit::{Action, Node, NodeId, Rect, Toggled, TreeId, TreeInfo, TreeUpdate};
    TREE.with(|t| {
        let t = t.borrow();
        let mut nodes = Vec::with_capacity(t.committed.len() + 1);
        let mut root = Node::new(accesskit::Role::Window);
        root.set_label(title.to_string());
        let mut children = t.committed.iter().map(|n| NodeId(n.id as u64)).collect::<Vec<_>>();
        // an embedded program's announcements (embedded_announce)
        EMBEDDED_LIVE.with(|l| for (i, text) in l.borrow().iter().enumerate() {
            if text.is_empty() { continue }
            let id = NodeId(ROOT - 1 - i as u64);
            let mut node = Node::new(accesskit::Role::Label);
            node.set_value(text.clone());
            node.set_live(if i == 0 { accesskit::Live::Polite } else { accesskit::Live::Assertive });
            children.push(id);
            nodes.push((id, node));
        });
        root.set_children(children);
        nodes.insert(0, (NodeId(ROOT), root));
        for n in &t.committed {
            let mut node = Node::new(role_of(n.role));
            let (x, y, w, h) = n.rect;
            node.set_bounds(Rect { x0: x * scale, y0: y * scale, x1: (x + w) * scale, y1: (y + h) * scale });
            // AccessKit reads a text's content from its value
            if n.flags & TEXT != 0 {
                if !n.label.is_empty() { node.set_value(n.label.clone()); }
            } else if !n.label.is_empty() {
                node.set_label(n.label.clone());
            }
            if let Some(v) = n.value.as_ref().filter(|v| n.flags & TEXT == 0 || !v.is_empty()) { node.set_value(v.clone()); }
            if n.flags & FOCUSABLE != 0 { node.add_action(Action::Focus); }
            if n.flags & CLICKABLE != 0 { node.add_action(Action::Click); }
            if n.flags & ADJUSTABLE != 0 { node.add_action(Action::Increment); node.add_action(Action::Decrement); }
            if n.flags & CHECKABLE != 0 { node.set_toggled(if n.flags & CHECKED != 0 { Toggled::True } else { Toggled::False }); }
            else if n.flags & CHECKED != 0 { node.set_toggled(Toggled::True); }
            if n.flags & LIVE_POLITE != 0 { node.set_live(accesskit::Live::Polite); }
            if n.flags & LIVE_ASSERTIVE != 0 { node.set_live(accesskit::Live::Assertive); }
            if n.flags & SELECTED != 0 { node.set_selected(true); }
            if n.flags & DISABLED != 0 { node.set_disabled(); }
            if n.flags & HAS_POPUP != 0 {
                node.set_expanded(n.flags & POPUP_OPEN != 0);
                node.set_has_popup(if n.flags & POPUP_LISTBOX != 0 { accesskit::HasPopup::Listbox } else { accesskit::HasPopup::Menu });
            }
            nodes.push((NodeId(n.id as u64), node));
        }
        let focus = if t.focus > 0 && t.committed.iter().any(|n| n.id == t.focus) { NodeId(t.focus as u64) } else { NodeId(ROOT) };
        TreeUpdate { nodes, tree: Some(TreeInfo::new(NodeId(ROOT))), tree_id: TreeId::ROOT, focus }
    })
}

/// Take "the tree changed since the last update" (set by a11y_commit).
pub fn take_changed() -> bool {
    TREE.with(|t| std::mem::replace(&mut t.borrow_mut().changed, false))
}

pub fn set_active(on: bool) { ACTIVE.with(|a| a.set(on)); }

/// An AccessKit action as an ABI event-12 action code (docs/abi.md §4.4).
pub fn action_code(a: accesskit::Action) -> Option<i64> {
    match a {
        accesskit::Action::Click => Some(1),
        accesskit::Action::Focus => Some(2),
        accesskit::Action::Increment => Some(3),
        accesskit::Action::Decrement => Some(4),
        _ => None,
    }
}

/// Android tests (`debug.almide_ui.a11y` = 1): the committed tree to logcat,
/// framed by `a11y-begin <scale>` / `a11y-end`, lines as in the dump file.
pub fn log_if_requested(scale: f64) {
    // iOS (the simulator UI test): the same text, in a file
    let file = if cfg!(target_os = "android") { None } else { std::env::var("ALMIDE_UI_A11Y_LOG").ok() };
    if !(cfg!(target_os = "android") && crate::sys::test_flag("A11Y")) && file.is_none() { return }
    let clean = |s: &str| s.replace(['\t', '\n'], " ");
    let mut out = format!("a11y-begin {scale}\n");
    TREE.with(|t| for n in &t.borrow().committed {
        out.push_str(&format!("{}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{}\t{}\t{}\n",
            n.role, n.rect.0, n.rect.1, n.rect.2, n.rect.3, n.flags, clean(&n.label), clean(n.value.as_deref().unwrap_or(""))));
    });
    out.push_str("a11y-end");
    if let Some(path) = file {
        // written whole, then renamed: a reader never sees half a tree
        let tmp = format!("{path}.tmp");
        if std::fs::write(&tmp, &out).is_ok() { let _ = std::fs::rename(&tmp, &path); }
        return;
    }
    // logcat truncates long entries: one line per entry
    for line in out.lines() { crate::sys::log_line(line); }
}
