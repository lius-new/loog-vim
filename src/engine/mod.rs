//! Vim's modes over a text. Nothing here knows about the host: a key, the
//! text and the caret go in, a [`Step`] comes out. All offsets are bytes of the text.

mod command;
mod config;
mod ex;
mod line;
mod motion;
mod object;
mod operator;
mod places;
mod register;
mod search;
#[cfg(test)]
mod tests;
mod text;
mod visual;

use std::collections::HashMap;
use std::ops::Range;

pub use config::Mapped;
pub use ex::Window;

use config::{Mapping, Options};
use object::{matching, text_object};
use places::Mark;
use register::{Paste, Register};
use search::Search;
use text::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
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
    /// Answer with [`Vim::pasted`].
    ReadClipboard,
    Window(Window),
    /// An application command, without `host.`.
    Command(&'static str),
    /// `:source`: the document is a vimrc.
    Source,
}

/// Where the view puts the caret after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    Top,
    Center,
    Bottom,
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
    unnamed: Register,
    registers: HashMap<char, Register>,
    /// The register the command being read names.
    chosen: Option<char>,
    /// Text for the clipboard, until [`Vim::take_copy`].
    copy: Option<String>,
    paste_wanted: Option<Paste>,
    reveal: Option<Reveal>,
    /// The two ends of the visual selection.
    anchor: usize,
    cursor: usize,
    /// Lines the view shows, for `ctrl+d` and `ctrl+u`; 0 until known.
    rows: usize,
    /// The last `f`, `F`, `t` or `T`, for `;` and `,`.
    find: Option<(char, char)>,
    /// The column `j` and `k` aim for.
    column: Option<usize>,
    /// The line being typed, and what opened it.
    line: Option<(char, String)>,
    message: Option<String>,
    last_search: Option<Search>,
    /// Whether matches of the last search stay marked.
    marked: bool,
    /// The lines selected when `:` was typed in Visual mode.
    selected_lines: Option<(usize, usize)>,
    options: Options,
    mappings: Vec<Mapping>,
    /// Keys that may yet be a mapping.
    held: Vec<String>,
    leader: String,
    /// The path of the text.
    file: String,
    line_marks: HashMap<(String, char), Mark>,
    file_marks: HashMap<char, Mark>,
    marks_changed: bool,
}

/// `ctrl+w` as a character among the keys of a command.
const CTRL_W: char = '\u{17}';

/// `None` while more keys are needed.
type Parsed = Option<Step>;

impl Vim {
    /// Handles one key: a typed character as itself, anything else by its name
    /// (`escape`, `left`, `ctrl+r`).
    pub fn press(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let caret = floor(text, caret);
        self.message = None;
        if self.line.is_some() {
            return self.line_key(text, caret, key);
        }
        match self.mode {
            Mode::Insert => self.insert(text, caret, key),
            Mode::Normal | Mode::Visual | Mode::VisualLine => self.normal(text, caret, key),
        }
    }

    /// Text a step wants on the clipboard.
    pub fn take_copy(&mut self) -> Option<String> {
        self.copy.take()
    }

    /// Where a step wants the view to put the caret.
    pub fn take_reveal(&mut self) -> Option<Reveal> {
        self.reveal.take()
    }

    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows;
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

    /// Normal and Visual mode.
    fn normal(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let key = match key {
            "escape" | "ctrl+[" => {
                self.pending.clear();
                if !self.visual() {
                    return Step::Nothing;
                }
                self.mode = Mode::Normal;
                return moved(normal_caret(text, self.cursor));
            }
            "ctrl+d" | "ctrl+u" => {
                self.pending.clear();
                return self.half_page(text, caret, key == "ctrl+d");
            }
            "ctrl+r" => {
                self.pending.clear();
                return Step::Redo(1);
            }
            "ctrl+o" | "ctrl+i" | "tab" => {
                self.pending.clear();
                return Step::Command(if key == "ctrl+o" {
                    "pane.go_back"
                } else {
                    "pane.go_forward"
                });
            }
            "ctrl+w" => CTRL_W,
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
        let mut keys = keys.into_iter();
        let step = if self.visual() {
            self.visual_command(text, &mut keys)
        } else {
            self.command(text, caret, &mut keys)
        };
        match step {
            Some(step) => {
                self.pending.clear();
                step
            }
            None => Step::Nothing,
        }
    }

    fn half_page(&mut self, text: &str, caret: usize, down: bool) -> Step {
        let rows = if self.rows == 0 { 30 } else { self.rows };
        let from = if self.visual() { self.cursor } else { caret };
        let key = if down { 'j' } else { 'k' };
        let mut none = std::iter::empty();
        let Some(Some((to, _))) = self.motion(
            text,
            floor(text, from),
            key,
            Some((rows / 2).max(1)),
            &mut none,
        ) else {
            return Step::Nothing;
        };
        self.cursor = normal_caret(text, to);
        self.reveal = Some(Reveal::Center);
        moved(self.cursor)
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

/// A step that only moves the caret.
fn moved(caret: usize) -> Step {
    Step::Change {
        edits: Vec::new(),
        caret,
        group: None,
    }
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
