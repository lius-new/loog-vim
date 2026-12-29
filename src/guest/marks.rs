//! Keeps the editor's marks on what the search found.

use super::loog::editor::selection::Range;
use super::loog::editor::write::{self, Action, Request};
use super::loog::extension::host;
use super::session::State;
use crate::engine::Mode;

impl State {
    /// Sends the marks when they differ from the last sent. They change no text, so
    /// nothing waits for the answer.
    pub(super) fn mark(&mut self) {
        // Typing takes the marks away, and every letter would ask for them again.
        if self.pending.is_some() || self.awaiting.is_some() || self.vim.mode == Mode::Insert {
            return;
        }
        let Some(document) = self.focused else {
            return;
        };
        let Some(&(lifecycle, version)) = self.documents.get(&document) else {
            return;
        };
        let sent =
            matches!(&self.marks, Some((known, at, _)) if *known == document && *at == version);
        if !self.vim.marking() && !sent {
            return;
        }
        if self.read(document, version).is_err() {
            return;
        }
        let Some((_, version, text)) = &self.text else {
            return;
        };
        let version = *version;
        let ranges = if self.on {
            self.vim.marks(text)
        } else {
            Vec::new()
        };
        let now = (document, version, ranges);
        if self.marks.as_ref() == Some(&now) {
            return;
        }
        // Nothing to take away from a text that was never marked.
        if now.2.is_empty() && !sent {
            self.marks = Some(now);
            return;
        }
        let ranges = now
            .2
            .iter()
            .map(|range| Range {
                start: range.start as u64,
                end: range.end as u64,
            })
            .collect();
        match write::submit(&Request {
            document,
            lifecycle,
            version,
            action: Action::Highlight(ranges),
        }) {
            Ok(_) => self.marks = Some(now),
            Err(error) => host::log(1, &format!("cannot mark the matches: {error}")),
        }
    }
}
