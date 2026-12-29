//! What is known of the documents, the caret and the keys that wait.

use super::loog::editor::selection::{Caret, Event};
use super::loog::extension::host;
use super::loog::extension::types::{ByteRange, DocumentRef, HostError};
use crate::engine::Vim;
use std::collections::{HashMap, VecDeque};

/// The write Loog has not answered.
pub(super) struct Pending {
    pub(super) ticket: u64,
    pub(super) document: u64,
    /// The engine before the key, to go back to if the write is refused.
    pub(super) before: Vim,
    pub(super) key: String,
    pub(super) edits: Vec<(std::ops::Range<usize>, String)>,
    /// Undo or redo: the new text is known only to Loog.
    pub(super) history: bool,
    /// Asked for the clipboard, for a paste.
    pub(super) paste: bool,
    /// Asked what the view shows, for `H` `M` `L`.
    pub(super) view: Option<char>,
    pub(super) retried: bool,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) loaded: bool,
    pub(super) on: bool,
    pub(super) vim: Vim,
    /// `(lifecycle, version)` of each open document.
    pub(super) documents: HashMap<u64, (u64, u64)>,
    pub(super) focused: Option<u64>,
    /// The caret the next key starts from.
    pub(super) caret: usize,
    /// The last caret Loog reported.
    pub(super) seen: usize,
    /// The primary selection as Loog last reported it, `(start, end, reversed)`.
    pub(super) shown: (usize, usize, bool),
    /// `(document, version, text)` of the focused document.
    pub(super) text: Option<(u64, u64, String)>,
    pub(super) pending: Option<Pending>,
    /// A version of a document that has to arrive before the next key.
    pub(super) awaiting: Option<(u64, u64)>,
    /// Keys waiting, each with whether it was refused once already and whether it
    /// comes from a mapping.
    pub(super) queue: VecDeque<(String, bool, bool)>,
    /// The path of each open document.
    pub(super) paths: HashMap<u64, String>,
    /// The file marks, as storage keeps them.
    pub(super) kept: String,
    /// The `set` lines chosen from the menu.
    pub(super) chosen_options: String,
    /// What `:source` was last given.
    pub(super) vimrc: String,
    /// The marks last sent: `(document, version, ranges)`.
    pub(super) marks: Option<(u64, u64, Vec<std::ops::Range<usize>>)>,
    pub(super) label: Option<u64>,
    /// Where the caret last was in Insert mode: `(document, version, caret)`.
    pub(super) heard: Option<(u64, u64, usize)>,
}

pub(super) fn head(caret: &Caret) -> usize {
    (if caret.reversed {
        caret.range.start
    } else {
        caret.range.end
    }) as usize
}

pub(super) fn shown(caret: &Caret) -> (usize, usize, bool) {
    let (start, end) = (caret.range.start as usize, caret.range.end as usize);
    (start, end, caret.reversed && start != end)
}

impl State {
    pub(super) fn set_on(&mut self, on: bool) {
        self.on = on;
        self.vim = Vim::default();
        self.configure();
        self.vim.restore_marks(&self.kept);
        self.pending = None;
        self.awaiting = None;
        self.queue.clear();
        self.publish();
    }

    /// The vimrc, then what was chosen from the menu, then what Loog's settings force.
    pub(super) fn configure(&mut self) {
        self.vim.reset_options();
        self.vim.configure(&self.vimrc);
        self.vim.configure(&self.chosen_options);
        for name in ["ignorecase", "smartcase", "hlsearch", "clipboard"] {
            if let Some(on) = forced(name) {
                self.vim.configure(&set_line(name, on));
            }
        }
    }

    pub(super) fn document(&mut self, reference: &DocumentRef) {
        self.paths
            .insert(reference.document, reference.path.clone());
        self.version(reference.document, reference.lifecycle, reference.version);
    }

    /// Events of writes already answered may still arrive, so a version never goes back
    /// within a lifecycle.
    pub(super) fn version(&mut self, document: u64, lifecycle: u64, version: u64) {
        let entry = self
            .documents
            .entry(document)
            .or_insert((lifecycle, version));
        if entry.0 != lifecycle {
            *entry = (lifecycle, version);
            self.text = None;
        }
        entry.1 = entry.1.max(version);
    }

    pub(super) fn selection(&mut self, event: Event) {
        let mut pointed = None;
        let focused = match event {
            Event::Changed(state) => {
                if let Some(primary) = state.selections.first() {
                    self.seen = head(primary);
                    let now = shown(primary);
                    // Not what a write left: the pointer or a command selected it.
                    if self.pending.is_none() && self.on && now != self.shown {
                        pointed = Some(now);
                    }
                    self.shown = now;
                }
                // While a write is unanswered, a report may be of the text before it.
                if self.pending.is_none() {
                    self.caret = self.seen;
                }
                Some(state.document)
            }
            Event::Focused(document) => document,
        };
        if focused != self.focused {
            self.focused = focused;
            self.caret = self.seen;
            self.queue.clear();
            // A selection belongs to the document it was made in.
            if self.vim.visual() {
                self.vim.selected("", 0..0, false);
                self.publish();
            }
        }
        if let Some(selection) = pointed {
            self.pointed(selection);
        }
    }

    /// Starts or ends Visual mode to match a selection made outside Vim.
    fn pointed(&mut self, (start, end, reversed): (usize, usize, bool)) {
        if start == end && !self.vim.visual() {
            return;
        }
        let Some((document, &(_, version))) = self
            .focused
            .and_then(|d| Some((d, self.documents.get(&d)?)))
        else {
            return;
        };
        if self.read(document, version).is_err() {
            return;
        }
        let Some((_, _, text)) = &self.text else {
            return;
        };
        let mode = self.vim.mode;
        let end = end.min(text.len());
        self.vim.selected(text, start.min(end)..end, reversed);
        if self.vim.mode != mode {
            self.publish();
        }
    }

    /// The focused document's text at the version Loog last announced.
    pub(super) fn read(&mut self, document: u64, version: u64) -> Result<(), HostError> {
        if matches!(&self.text, Some((known, at, _)) if *known == document && *at == version) {
            return Ok(());
        }
        let captured = host::capture_document(document)?;
        let text = host::read_range(
            captured.snapshot,
            ByteRange {
                start: 0,
                end: captured.length,
            },
        );
        host::release_snapshot(captured.snapshot);
        self.text = Some((document, captured.document.version, text?));
        Ok(())
    }
}

/// The `:set` line that turns an option on or off.
pub(super) fn set_line(name: &str, on: bool) -> String {
    match (name, on) {
        ("clipboard", true) => "set clipboard=unnamed".to_owned(),
        ("clipboard", false) => "set clipboard=".to_owned(),
        (name, true) => format!("set {name}"),
        (name, false) => format!("set no{name}"),
    }
}

/// What the Settings page says of an option; nothing when the vimrc decides.
pub(super) fn forced(name: &str) -> Option<bool> {
    let key = match name {
        "ignorecase" => "loog.vim.ignore_case",
        "smartcase" => "loog.vim.smart_case",
        "hlsearch" => "loog.vim.highlight_search",
        _ => "loog.vim.system_clipboard",
    };
    match host::get_setting(key)?.as_str() {
        "\"on\"" => Some(true),
        "\"off\"" => Some(false),
        _ => None,
    }
}
