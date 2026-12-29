//! Visual mode, by character (`v`) and by line (`V`). The selection is between where it
//! began and the caret, both ends taken.

use super::*;

impl Vim {
    pub fn visual(&self) -> bool {
        matches!(self.mode, Mode::Visual | Mode::VisualLine)
    }

    /// What the editor should show selected, and whether the caret is at its start.
    pub fn selection(&self, text: &str) -> Option<(Range<usize>, bool)> {
        if !self.visual() {
            return None;
        }
        let (anchor, cursor) = (floor(text, self.anchor), floor(text, self.cursor));
        let (first, last) = (anchor.min(cursor), anchor.max(cursor));
        let range = if self.mode == Mode::Visual {
            let end = if last < text.len() {
                after(text, last)
            } else {
                last
            };
            first..end
        } else {
            line_start(text, first)..line_end(text, last)
        };
        Some((range, cursor < anchor))
    }

    /// The editor's selection changed by other means, such as the pointer: a selection
    /// starts Visual mode and a plain caret ends it.
    pub fn selected(&mut self, text: &str, range: Range<usize>, reversed: bool) {
        if self.mode == Mode::Insert {
            return;
        }
        self.pending.clear();
        if range.is_empty() {
            self.mode = Mode::Normal;
            return;
        }
        let (first, last) = (floor(text, range.start), before(text, range.end));
        (self.anchor, self.cursor) = if reversed {
            (last, first)
        } else {
            (first, last)
        };
        self.mode = Mode::Visual;
    }

    pub(super) fn start_visual(&mut self, caret: usize, mode: Mode) -> Step {
        self.mode = mode;
        self.anchor = caret;
        self.cursor = caret;
        self.column = None;
        moved(caret)
    }

    pub(super) fn visual_command(
        &mut self,
        text: &str,
        keys: &mut impl Iterator<Item = char>,
    ) -> Parsed {
        let caret = floor(text, self.cursor);
        let mut key = keys.next()?;
        self.named(&mut key, keys)?;
        let count = read_count(&mut key, keys)?;
        let times = count.unwrap_or(1);
        let Some((range, _)) = self.selection(text) else {
            return Some(Step::Nothing);
        };
        let lines = self.mode == Mode::VisualLine;
        let step = match key {
            'v' | 'V' => {
                let mode = if key == 'v' {
                    Mode::Visual
                } else {
                    Mode::VisualLine
                };
                if mode == self.mode {
                    self.leave_visual();
                } else {
                    self.mode = mode;
                }
                moved(caret)
            }
            ':' => {
                self.selected_lines = Some((range.start, before(text, range.end).max(range.start)));
                self.leave_visual();
                self.open_line(':', "'<,'>");
                moved(caret)
            }
            '/' | '?' => {
                self.open_line(key, "");
                Step::Nothing
            }
            'n' | 'N' => self.jump(text, caret, key == 'N', times),
            '*' | '#' => self.search_word(text, caret, key == '*'),
            'o' => {
                std::mem::swap(&mut self.anchor, &mut self.cursor);
                self.column = None;
                moved(self.cursor)
            }
            'd' | 'x' | 'y' | 'c' | 's' => {
                let operator = match key {
                    'x' => 'd',
                    's' => 'c',
                    other => other,
                };
                self.operate(text, operator, range, lines)
            }
            'D' | 'X' => self.operate(text, 'd', range, true),
            'C' | 'S' => self.operate(text, 'c', range, true),
            'Y' => self.operate(text, 'y', range, true),
            'p' | 'P' => self.put(text, caret, true, times),
            '~' | 'u' | 'U' => {
                self.leave_visual();
                let new: String = text[range.clone()]
                    .chars()
                    .map(|c| match key {
                        'u' => c.to_lowercase().collect(),
                        'U' => c.to_uppercase().collect(),
                        _ => command::swap_case(c),
                    })
                    .collect::<Vec<String>>()
                    .concat();
                let result = replaced(text, &range, &new);
                let at = normal_caret(&result, range.start);
                change(range, new, at)
            }
            'r' => {
                let with = keys.next()?;
                self.leave_visual();
                let new: String = text[range.clone()]
                    .chars()
                    .map(|c| if matches!(c, '\n' | '\r') { c } else { with })
                    .collect();
                let at = range.start;
                change(range, new, at)
            }
            'J' => {
                self.leave_visual();
                let breaks = text[range.clone()].matches('\n').count().max(1);
                command::join(text, range.start, breaks)
            }
            'i' | 'a' => {
                let object = keys.next()?;
                if let Some(found) = text_object(text, caret, key == 'a', object) {
                    if !found.is_empty() {
                        self.anchor = found.start;
                        self.cursor = before(text, found.end);
                        self.mode = Mode::Visual;
                    }
                }
                moved(self.cursor)
            }
            _ => match self.motion(text, caret, key, count, keys)? {
                Some((to, _)) => {
                    if !matches!(key, 'j' | 'k' | '$') {
                        self.column = None;
                    }
                    self.cursor = normal_caret(text, to);
                    moved(self.cursor)
                }
                None => Step::Nothing,
            },
        };
        Some(step)
    }

    fn leave_visual(&mut self) {
        self.mode = Mode::Normal;
    }

    fn operate(&mut self, text: &str, operator: char, range: Range<usize>, lines: bool) -> Step {
        self.leave_visual();
        self.column = None;
        if !lines {
            return self.apply(text, operator, range);
        }
        let first = line_start(text, range.start);
        let count = text[first..line_start(text, range.end)]
            .matches('\n')
            .count();
        self.apply_lines(text, operator, first, count + 1)
    }

    /// Puts a register over the selection; what was there goes to the unnamed register.
    pub(super) fn put_over(&mut self, text: &str, register: Register, times: usize) -> Step {
        let Some((mut range, _)) = self.selection(text) else {
            return Step::Nothing;
        };
        let lines = self.mode == Mode::VisualLine;
        self.leave_visual();
        let mut new = register.text.repeat(times.min(1000));
        let line = newline(text);
        if lines {
            // The line break after the selection stays.
            if let Some(cut) = new.strip_suffix(line) {
                new = cut.to_owned();
            }
        } else if register.lines {
            new = format!("{line}{new}");
        }
        range.end = range.end.max(range.start);
        self.chosen = None;
        self.store(text[range.clone()].to_owned(), lines);
        let result = replaced(text, &range, &new);
        let last = range.start + new.len() - new.chars().last().map_or(0, char::len_utf8);
        let at = normal_caret(&result, if lines { range.start } else { last });
        change(range, new, at)
    }
}
