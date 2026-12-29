//! Vim's Normal and Insert modes over a text. Nothing here knows about the host: a key, the
//! text and the caret go in, a [`Step`] comes out. All offsets are bytes of the text.

mod command;
mod motion;
mod object;
mod operator;
#[cfg(test)]
mod tests;
mod text;

use std::ops::Range;

use object::{matching, text_object};
use text::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
}

/// Whether a change opens or closes an undo step that typing belongs to as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Open,
    Close,
}

/// What a key asks of the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Change {
        edits: Vec<(Range<usize>, String)>,
        /// In the text after the edits.
        caret: usize,
        group: Option<Group>,
    },
    Undo(usize),
    Redo(usize),
}

#[derive(Clone, Default)]
struct Register {
    text: String,
    /// Whole lines, each with its line break.
    lines: bool,
}

/// How a motion's ends count for an operator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Span {
    Exclusive,
    Inclusive,
    Lines,
}

#[derive(Clone, Default)]
pub struct Vim {
    pub mode: Mode,
    /// The keys of a command that is not complete.
    pending: Vec<char>,
    register: Register,
    /// The last `f`, `F`, `t` or `T`, for `;` and `,`.
    find: Option<(char, char)>,
    /// The column `j` and `k` aim for.
    column: Option<usize>,
}

/// `None` while more keys are needed.
type Parsed = Option<Step>;

impl Vim {
    /// Handles one key: a typed character as itself, anything else by its name
    /// (`escape`, `left`, `ctrl+r`).
    pub fn press(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let caret = floor(text, caret);
        match self.mode {
            Mode::Insert => self.insert(text, caret, key),
            Mode::Normal => self.normal(text, caret, key),
        }
    }

    /// Keys typed before the editor took typing back arrive here as well.
    fn insert(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let typed = |range: Range<usize>, new: &str| {
            let caret = range.start + new.len();
            Step::Change {
                edits: vec![(range, new.to_owned())],
                caret,
                group: None,
            }
        };
        match key {
            "escape" | "ctrl+[" => {
                self.mode = Mode::Normal;
                let caret = if caret > line_start(text, caret) {
                    before(text, caret)
                } else {
                    caret
                };
                Step::Change {
                    edits: Vec::new(),
                    caret,
                    group: Some(Group::Close),
                }
            }
            "enter" => typed(caret..caret, newline(text)),
            "tab" => typed(caret..caret, "\t"),
            "backspace" if caret > 0 => typed(before(text, caret)..caret, ""),
            _ if key.chars().count() == 1 => typed(caret..caret, key),
            _ => Step::Nothing,
        }
    }

    fn normal(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let key = match key {
            "escape" | "ctrl+[" => {
                self.pending.clear();
                return Step::Nothing;
            }
            "ctrl+r" => {
                self.pending.clear();
                return Step::Redo(1);
            }
            "left" | "backspace" => 'h',
            "right" => 'l',
            "up" => 'k',
            "down" => 'j',
            "home" => '0',
            "end" => '$',
            "enter" => '+',
            "delete" => 'x',
            _ => {
                let mut characters = key.chars();
                match (characters.next(), characters.next()) {
                    (Some(character), None) => character,
                    _ => return Step::Nothing,
                }
            }
        };
        self.pending.push(key);
        let keys = self.pending.clone();
        match self.command(text, caret, &mut keys.into_iter()) {
            Some(step) => {
                self.pending.clear();
                step
            }
            None => Step::Nothing,
        }
    }
}

/// The count before a command, leaving the first key after it in `key`.
fn read_count(key: &mut char, keys: &mut impl Iterator<Item = char>) -> Option<Option<usize>> {
    let mut count: Option<usize> = None;
    while key.is_ascii_digit() && (*key != '0' || count.is_some()) {
        let digit = *key as usize - '0' as usize;
        count = Some((count.unwrap_or(0) * 10 + digit).min(1_000_000));
        *key = keys.next()?;
    }
    Some(count)
}

fn change(range: Range<usize>, text: String, caret: usize) -> Step {
    Step::Change {
        edits: vec![(range, text)],
        caret,
        group: None,
    }
}

pub fn replaced(text: &str, range: &Range<usize>, new: &str) -> String {
    let mut result = text.to_owned();
    result.replace_range(range.clone(), new);
    result
}
