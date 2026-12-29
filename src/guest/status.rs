//! Tells Loog the mode: the key rules, capture and the status bar follow it.

use super::CAPTURE;
use super::loog::context::keys::{self, Value};
use super::loog::extension::host;
use super::loog::extension::types::{UiDescription, UiKind, UiParent};
use super::loog::ui::tree::{self, Placement, Relation, Target};
use super::session::State;
use crate::engine::Mode;

fn label_description(mode: Mode) -> UiDescription {
    let text = match mode {
        Mode::Normal => "-- NORMAL --",
        Mode::Insert => "-- INSERT --",
    };
    UiDescription {
        id: "mode".into(),
        kind: UiKind::Text,
        text: Some(text.into()),
        icon: None,
        foreground: None,
        background: None,
        width: Some(104.0),
        height: Some(20.0),
        padding: 0.0,
        gap: 0.0,
        visible: true,
        label: Some(text.into()),
    }
}

fn set_key(name: &str, value: Option<&str>) {
    let result = match value {
        Some(value) => keys::set(name, &Value::Text(value.into())),
        None => keys::clear(name),
    };
    if let Err(error) = result {
        host::log(2, &format!("cannot set {name}: {error}"));
    }
}

impl State {
    pub(super) fn publish(&mut self) {
        let mode = self.on.then_some(self.vim.mode);
        set_key(
            "input.mode",
            mode.map(|mode| match mode {
                Mode::Normal => "normal",
                Mode::Insert => "insert",
            }),
        );
        set_key(
            "input.capture",
            (mode == Some(Mode::Normal)).then_some(CAPTURE),
        );
        match (mode, self.label) {
            (Some(mode), Some(node)) => {
                host::ui_update(node, &label_description(mode)).ok();
            }
            (Some(mode), None) => {
                let parent = UiParent::Mount("ui.detached".into());
                let Ok(node) = host::ui_create(&parent, &label_description(mode)) else {
                    return;
                };
                tree::place(
                    node,
                    &Placement {
                        target: Target::PublicId("statusbar.right".into()),
                        relation: Relation::Before,
                        order: 0,
                    },
                )
                .ok();
                self.label = Some(node);
            }
            (None, Some(node)) => {
                host::ui_remove(node).ok();
                self.label = None;
            }
            (None, None) => {}
        }
    }
}
