//! Tells Loog the mode: the key rules, capture and the status bar follow it.

use super::CAPTURE;
use super::loog::context::keys::{self, Value};
use super::loog::extension::host;
use super::loog::extension::types::{UiDescription, UiKind, UiParent};
use super::loog::ui::tree::{self, Placement, Relation, Target};
use super::session::State;
use crate::engine::Mode;

/// The line being typed or its answer, else the mode.
fn words(mode: Mode, status: Option<String>) -> String {
    status.unwrap_or_else(|| {
        match mode {
            Mode::Normal => "-- NORMAL --",
            Mode::Insert => "-- INSERT --",
            Mode::Visual => "-- VISUAL --",
            Mode::VisualLine => "-- VISUAL LINE --",
            Mode::VisualBlock => "-- VISUAL BLOCK --",
            Mode::Replace => "-- REPLACE --",
        }
        .into()
    })
}

/// The node the dropdown is drawn in; it takes the dropdown's own width.
fn node_description(words: &str) -> UiDescription {
    UiDescription {
        id: "mode".into(),
        kind: UiKind::Block,
        text: None,
        icon: None,
        foreground: None,
        background: None,
        width: None,
        height: Some(20.0),
        padding: 0.0,
        gap: 0.0,
        visible: true,
        label: Some(words.into()),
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
                Mode::Visual | Mode::VisualLine | Mode::VisualBlock => "visual",
                Mode::Replace => "replace",
            }),
        );
        let commands = mode.filter(|mode| *mode != Mode::Insert);
        set_key("input.capture", commands.map(|_| CAPTURE));
        set_key("input.caret", commands.map(|_| "block"));
        let Some(mode) = mode else {
            if let Some(node) = self.label.take() {
                host::ui_remove(node).ok();
            }
            return;
        };
        let words = words(mode, self.vim.status());
        let node = match self.label {
            Some(node) => {
                host::ui_update(node, &node_description(&words)).ok();
                node
            }
            None => {
                let parent = UiParent::Mount("ui.detached".into());
                let Ok(node) = host::ui_create(&parent, &node_description(&words)) else {
                    return;
                };
                tree::place(
                    node,
                    &Placement {
                        target: Target::PublicId("statusbar.left".into()),
                        relation: Relation::Append,
                        order: 0,
                    },
                )
                .ok();
                self.label = Some(node);
                node
            }
        };
        self.draw_item(node, &words);
    }
}
