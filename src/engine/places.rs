//! Marks (`m`, `'`, `` ` ``), the places `Ctrl+O` and `Ctrl+I` go through, and the
//! commands that move between tabs and panes. `a` to `z` mark a line of one file; `A` to
//! `Z` also remember the file.

use super::*;

/// Places `Ctrl+O` remembers.
const JUMPS: usize = 100;

#[derive(Clone)]
pub(super) struct Mark {
    path: String,
    line: usize,
    column: usize,
    /// The line's words, to find it again after lines were added or removed above.
    content: String,
}

fn words(text: &str, line: usize) -> &str {
    text[line..line_end(text, line)].trim()
}

/// Where `mark` is in `text`: its line, or the nearest one that still reads the same.
fn offset(text: &str, mark: &Mark) -> usize {
    let starts: Vec<usize> = std::iter::successors(Some(0), |&at| next_line(text, at)).collect();
    let line = mark.line.min(starts.len() - 1);
    let line = if mark.content.is_empty() || words(text, starts[line]) == mark.content {
        line
    } else {
        (0..starts.len())
            .filter(|&at| words(text, starts[at]) == mark.content)
            .min_by_key(|&at| at.abs_diff(mark.line))
            .unwrap_or(line)
    };
    let start = starts[line];
    floor(text, (start + mark.column).min(line_end(text, start)))
}

impl Vim {
    /// The path of the text the next keys are pressed in.
    pub fn set_file(&mut self, path: &str) {
        if self.file != path {
            path.clone_into(&mut self.file);
        }
    }

    fn here(&self, text: &str, caret: usize) -> Mark {
        let start = line_start(text, caret);
        Mark {
            path: self.file.clone(),
            line: text[..start].matches('\n').count(),
            column: caret - start,
            content: words(text, start).chars().take(120).collect(),
        }
    }

    pub(super) fn set_mark(&mut self, text: &str, caret: usize, name: char) {
        if !name.is_ascii_alphabetic() {
            return;
        }
        let mark = self.here(text, caret);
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
        let at = offset(text, mark);
        Some(if exact {
            normal_caret(text, at)
        } else {
            first_non_blank(text, at)
        })
    }

    pub(super) fn jump_mark(&mut self, text: &str, caret: usize, name: char, exact: bool) -> Step {
        if let Some(at) = self.mark_here(text, name, exact) {
            self.push_jump(text, caret);
            self.column = None;
            self.cursor = at;
            return moved(at);
        }
        match self.file_marks.get(&name).cloned() {
            Some(mark) if mark.path != self.file => {
                self.push_jump(text, caret);
                Step::Window(Window::Open {
                    path: mark.path,
                    line: mark.line,
                    column: if exact { mark.column } else { 0 },
                })
            }
            _ => {
                self.message = Some(format!("Mark not set: {name}"));
                Step::Nothing
            }
        }
    }

    /// Remembers where a jump is made from.
    pub(super) fn push_jump(&mut self, text: &str, caret: usize) {
        let place = self.here(text, caret);
        self.jumps.truncate(self.jump_at);
        self.jumps
            .retain(|m| m.path != place.path || m.line != place.line);
        if self.jumps.len() >= JUMPS {
            self.jumps.remove(0);
        }
        self.jumps.push(place);
        self.jump_at = self.jumps.len();
    }

    /// `Ctrl+O`, or `Ctrl+I` with `forward`. Past what Vim remembers, the application's
    /// own history goes on.
    pub(super) fn travel(&mut self, text: &str, caret: usize, forward: bool) -> Step {
        if forward {
            if self.jump_at + 1 >= self.jumps.len() {
                return Step::Command("pane.go_forward");
            }
            self.jump_at += 1;
        } else {
            if self.jump_at == 0 {
                return Step::Command("pane.go_back");
            }
            // Where we are, so that forward comes back here.
            if self.jump_at == self.jumps.len() {
                let at = self.jump_at;
                self.push_jump(text, caret);
                self.jump_at = at.min(self.jumps.len() - 1);
                if self.jump_at == 0 {
                    return Step::Nothing;
                }
            }
            self.jump_at -= 1;
        }
        let place = self.jumps[self.jump_at].clone();
        self.column = None;
        if place.path == self.file {
            self.cursor = normal_caret(text, offset(text, &place));
            moved(self.cursor)
        } else {
            Step::Window(Window::Open {
                path: place.path,
                line: place.line,
                column: place.column,
            })
        }
    }

    /// The file marks to remember, when they changed.
    pub fn take_marks(&mut self) -> Option<String> {
        std::mem::take(&mut self.marks_changed).then(|| {
            self.file_marks
                .iter()
                .map(|(name, m)| {
                    format!(
                        "{name}\t{}\t{}\t{}\t{}\n",
                        m.line, m.column, m.path, m.content
                    )
                })
                .collect()
        })
    }

    pub fn restore_marks(&mut self, kept: &str) {
        for line in kept.lines() {
            let mut fields = line.splitn(5, '\t');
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
                    content: fields.next().unwrap_or_default().to_owned(),
                },
            );
        }
    }

    /// The key after `ctrl+w`.
    pub(super) fn window_command(&mut self, key: char) -> Step {
        Step::Command(match key {
            // Past the last pane, the part of the window that way.
            'h' => "workspace.focus_left",
            'j' => "workspace.focus_down",
            'k' => "workspace.focus_up",
            'l' => "workspace.focus_right",
            'w' | CTRL_W => "workspace.activate_next_pane",
            'v' => "pane.split_right",
            's' => "pane.split_down",
            'c' | 'q' => "pane.close_active_item",
            _ => return Step::Nothing,
        })
    }
}
