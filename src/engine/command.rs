//! Commands that are not an operator with a motion.

use super::*;

impl Vim {
    pub(super) fn command(
        &mut self,
        text: &str,
        caret: usize,
        keys: &mut impl Iterator<Item = char>,
    ) -> Parsed {
        let mut key = keys.next()?;
        let count = read_count(&mut key, keys)?;
        let times = count.unwrap_or(1);
        if matches!(key, 'd' | 'c' | 'y') {
            return self.operator(text, caret, key, count, keys);
        }
        let start = line_start(text, caret);
        let end = line_end(text, caret);
        // `times` characters from the caret, not past the line.
        let ahead = (0..times).fold(caret, |at, _| if at < end { after(text, at) } else { at });
        let behind = (0..times).fold(
            caret,
            |at, _| if at > start { before(text, at) } else { at },
        );
        let step = match key {
            'x' | 's' => {
                self.column = None;
                self.apply(text, if key == 'x' { 'd' } else { 'c' }, caret..ahead)
            }
            'X' => self.apply(text, 'd', behind..caret),
            'D' => self.apply(text, 'd', caret..end),
            'C' => self.apply(text, 'c', caret..end),
            'S' => self.apply_lines(text, 'c', caret, times),
            'Y' => self.apply_lines(text, 'y', caret, times),
            'r' => {
                let new = keys.next()?;
                let length = text[caret..ahead].chars().count();
                if length < times {
                    Step::Nothing
                } else {
                    let new: String = std::iter::repeat_n(new, times).collect();
                    let last = caret + new.len() - new.chars().last().map_or(0, char::len_utf8);
                    change(caret..ahead, new, last)
                }
            }
            '~' => {
                let new: String = text[caret..ahead].chars().map(swap_case).collect();
                if new.is_empty() {
                    Step::Nothing
                } else {
                    let at = caret + new.len();
                    let result = replaced(text, &(caret..ahead), &new);
                    change(caret..ahead, new, normal_caret(&result, at))
                }
            }
            'J' => join(text, caret, times.max(2) - 1),
            'p' | 'P' => self.paste(text, caret, key == 'P', times),
            'i' | 'a' | 'I' | 'A' => {
                let at = match key {
                    'i' => caret,
                    'a' if caret < end => after(text, caret),
                    'a' => caret,
                    'I' => first_non_blank(text, caret),
                    _ => end,
                };
                self.enter_insert(Vec::new(), at)
            }
            'o' | 'O' => {
                let indent = &text[start..first_non_blank(text, caret)];
                let line = newline(text);
                if key == 'o' {
                    let new = format!("{line}{indent}");
                    let at = end + new.len();
                    self.enter_insert(vec![(end..end, new)], at)
                } else {
                    let new = format!("{indent}{line}");
                    let at = start + indent.len();
                    self.enter_insert(vec![(start..start, new)], at)
                }
            }
            'u' => Step::Undo(times),
            _ => match self.motion(text, caret, key, count, keys)? {
                Some((to, _)) => {
                    if !matches!(key, 'j' | 'k' | '$') {
                        self.column = None;
                    }
                    Step::Change {
                        edits: Vec::new(),
                        caret: normal_caret(text, to),
                        group: None,
                    }
                }
                None => Step::Nothing,
            },
        };
        Some(step)
    }

    pub(super) fn paste(
        &mut self,
        text: &str,
        caret: usize,
        before_it: bool,
        times: usize,
    ) -> Step {
        if self.register.text.is_empty() {
            return Step::Nothing;
        }
        let new = self.register.text.repeat(times.min(1000));
        self.column = None;
        if !self.register.lines {
            let at = if before_it || line_end(text, caret) == caret {
                caret
            } else {
                after(text, caret)
            };
            let end = at + new.len() - new.chars().last().map_or(0, char::len_utf8);
            return change(at..at, new, end);
        }
        let line = newline(text);
        let end = line_end(text, caret);
        let (at, new, first) = if before_it {
            let start = line_start(text, caret);
            (start, new, start)
        } else if text[end..].starts_with(line) {
            (end + line.len(), new, end + line.len())
        } else {
            let new = format!("{line}{}", &new[..new.len() - line.len()]);
            (end, new, end + line.len())
        };
        let result = replaced(text, &(at..at), &new);
        change(at..at, new, first_non_blank(&result, first))
    }

    pub(super) fn enter_insert(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        caret: usize,
    ) -> Step {
        self.mode = Mode::Insert;
        self.column = None;
        Step::Change {
            edits,
            caret,
            group: Some(Group::Open),
        }
    }
}

fn swap_case(c: char) -> String {
    if c.is_lowercase() {
        c.to_uppercase().collect()
    } else {
        c.to_lowercase().collect()
    }
}

/// Joins the line with `caret` and the `breaks` after it, one space where each was.
fn join(text: &str, caret: usize, breaks: usize) -> Step {
    let start = line_end(text, caret);
    let (mut end, mut joined, mut at) = (start, String::new(), None);
    let mut last = text[line_start(text, caret)..start].chars().next_back();
    for _ in 0..breaks {
        let Some(next) = next_line(text, end) else {
            break;
        };
        end = line_end(text, next);
        let line = text[next..end].trim_start_matches([' ', '\t']);
        at = Some(start + joined.len());
        let spaced = !line.is_empty()
            && !line.starts_with(')')
            && last.is_some_and(|c| c != ' ' && c != '\t');
        if spaced {
            joined.push(' ');
        }
        joined.push_str(line);
        last = line.chars().next_back().or(last);
    }
    let Some(at) = at else {
        return Step::Nothing;
    };
    let result = replaced(text, &(start..end), &joined);
    change(start..end, joined, normal_caret(&result, at))
}
