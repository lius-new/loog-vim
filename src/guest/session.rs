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
    /// `(document, version, text)` of the focused document.
    pub(super) text: Option<(u64, u64, String)>,
    pub(super) pending: Option<Pending>,
    /// A version of a document that has to arrive before the next key.
    pub(super) awaiting: Option<(u64, u64)>,
    /// Keys waiting, each with whether it was refused once already.
    pub(super) queue: VecDeque<(String, bool)>,
    pub(super) label: Option<u64>,
}

pub(super) fn head(caret: &Caret) -> usize {
    (if caret.reversed {
        caret.range.start
    } else {
        caret.range.end
    }) as usize
}

impl State {
    pub(super) fn set_on(&mut self, on: bool) {
        self.on = on;
        self.vim = Vim::default();
        self.pending = None;
        self.awaiting = None;
        self.queue.clear();
        self.publish();
    }

    pub(super) fn document(&mut self, reference: &DocumentRef) {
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
        let focused = match event {
            Event::Changed(state) => {
                if let Some(primary) = state.selections.first() {
                    self.seen = head(primary);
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
