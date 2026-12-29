//! Marks (`m`, `'`, `` ` ``), and the commands that move between tabs, panes and places.
//! `a` to `z` mark a line of one file; `A` to `Z` also remember the file.

use super::*;

#[derive(Clone)]
pub(super) struct Mark {
    path: String,
    line: usize,
    column: usize,
}

/// The offset of a line and column of `text`, as near as it has one.
fn offset(text: &str, line: usize, column: usize) -> usize {
    let start = text
        .split_inclusive('\n')
        .take(line)
        .map(str::len)
        .sum::<usize>();
    let start = line_start(text, start.min(text.len()));
    floor(text, (start + column).min(line_end(text, start)))
}

impl Vim {
    /// The path of the text the next keys are pressed in.
    pub fn set_file(&mut self, path: &str) {
        if self.file != path {
            path.clone_into(&mut self.file);
        }
    }

    pub(super) fn set_mark(&mut self, text: &str, caret: usize, name: char) {
        if !name.is_ascii_alphabetic() {
            return;
        }
        let start = line_start(text, caret);
        let mark = Mark {
            path: self.file.clone(),
            line: text[..start].matches('\n').count(),
            column: caret - start,
        };
        if name.is_ascii_uppercase() {
            self.file_marks.insert(name, mark);
            self.marks_changed = true;
        } else {
            self.line_marks.insert((self.file.clone(), name), mark);
        }
    }

    /// Where the mark is in this file: with `exact` the column, else the line's first word.
    pub(super) fn mark_here(&self, text: &str, name: char, exact: bool) -> Option<usize> {
        let mark = if name.is_ascii_uppercase() {
            self.file_marks.get(&name).filter(|m| m.path == self.file)
        } else {
            self.line_marks.get(&(self.file.clone(), name))
        }?;
        let at = offset(text, mark.line, mark.column);
        Some(if exact {
            normal_caret(text, at)
        } else {
            first_non_blank(text, at)
        })
    }

    pub(super) fn jump_mark(&mut self, text: &str, name: char, exact: bool) -> Step {
        if let Some(at) = self.mark_here(text, name, exact) {
            self.column = None;
            self.cursor = at;
            return moved(at);
        }
        match self.file_marks.get(&name) {
            Some(mark) if mark.path != self.file => Step::Window(Window::Open {
                path: mark.path.clone(),
                line: mark.line,
                column: if exact { mark.column } else { 0 },
            }),
            _ => {
                self.message = Some(format!("Mark not set: {name}"));
                Step::Nothing
            }
        }
    }

    /// The file marks to remember, when they changed.
    pub fn take_marks(&mut self) -> Option<String> {
        std::mem::take(&mut self.marks_changed).then(|| {
            self.file_marks
                .iter()
                .map(|(name, m)| format!("{name}\t{}\t{}\t{}\n", m.line, m.column, m.path))
                .collect()
        })
    }

    pub fn restore_marks(&mut self, kept: &str) {
        for line in kept.lines() {
            let mut fields = line.splitn(4, '\t');
            let (Some(name), Some(at), Some(column), Some(path)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let (Some(name), Ok(at), Ok(column)) =
                (name.chars().next(), at.parse(), column.parse())
            else {
                continue;
            };
            self.file_marks.insert(
                name,
                Mark {
                    path: path.to_owned(),
                    line: at,
                    column,
                },
            );
        }
    }

    /// The key after `ctrl+w`.
    pub(super) fn window_command(&mut self, key: char) -> Step {
        Step::Command(match key {
            'h' => "workspace.activate_pane_left",
            'j' => "workspace.activate_pane_down",
            'k' => "workspace.activate_pane_up",
            'l' => "workspace.activate_pane_right",
            'w' | CTRL_W => "workspace.activate_next_pane",
            'v' => "pane.split_right",
            's' => "pane.split_down",
            'c' | 'q' => "pane.close_active_item",
            _ => return Step::Nothing,
        })
    }
}
