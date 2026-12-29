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
        self.named(&mut key, keys)?;
        let count = read_count(&mut key, keys)?;
        let times = count.unwrap_or(1);
        if matches!(key, 'd' | 'c' | 'y' | '>' | '<' | '=') {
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
            'p' | 'P' => self.put(text, caret, key == 'P', times),
            '.' => self.again(times),
            'q' => return self.toggle_recording(keys),
            '@' => {
                let name = keys.next()?;
                self.play_macro(name, times)
            }
            'R' => {
                self.mode = Mode::Replace;
                self.covered.clear();
                Step::Change {
                    edits: Vec::new(),
                    caret,
                    group: Some(Group::Open),
                }
            }
            CTRL_A => self.add(text, caret, times as i64),
            CTRL_X => self.add(text, caret, -(times as i64)),
            CTRL_V => self.start_visual(caret, Mode::VisualBlock),
            'H' | 'M' | 'L' => {
                self.push_jump(text, caret);
                self.column = None;
                Step::ViewLine(key)
            }
            'v' => self.start_visual(caret, Mode::Visual),
            'V' => self.start_visual(caret, Mode::VisualLine),
            'z' => {
                self.reveal = Some(match keys.next()? {
                    't' => Reveal::Top,
                    'z' => Reveal::Center,
                    'b' => Reveal::Bottom,
                    _ => return Some(Step::Nothing),
                });
                moved(caret)
            }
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
            'u' => {
                self.repeat.skip = true;
                Step::Undo(times)
            }
            'K' => Step::Command("editor.hover"),
            CTRL_W => {
                let next = keys.next()?;
                self.window_command(next)
            }
            'm' => {
                let name = keys.next()?;
                self.set_mark(text, caret, name);
                Step::Nothing
            }
            '\'' | '`' => {
                let name = keys.next()?;
                self.jump_mark(text, caret, name, key == '`')
            }
            'g' => match keys.next()? {
                how @ ('u' | 'U' | '~') => return self.operator(text, caret, how, count, keys),
                'J' => edit::join_as_is(text, caret, times.max(2) - 1),
                'v' => match self.last_visual {
                    Some((anchor, cursor, mode)) => {
                        self.mode = mode;
                        self.anchor = floor(text, anchor);
                        self.cursor = floor(text, cursor);
                        moved(self.cursor)
                    }
                    None => Step::Nothing,
                },
                to @ ('d' | 'D' | 'y' | 'I') => {
                    self.push_jump(text, caret);
                    Step::Command(match to {
                        'd' => "editor.go_to_definition",
                        'D' => "editor.go_to_declaration",
                        'y' => "editor.go_to_type_definition",
                        _ => "editor.go_to_implementation",
                    })
                }
                'r' => Step::Command("editor.find_all_references"),
                't' => Step::Command("pane.activate_next_item"),
                'T' => Step::Command("pane.activate_prev_item"),
                'g' => {
                    let mut again = std::iter::once('g');
                    let (to, _) = self.motion(text, caret, 'g', count, &mut again)??;
                    self.push_jump(text, caret);
                    self.column = None;
                    moved(normal_caret(text, to))
                }
                _ => Step::Nothing,
            },
            ':' | '/' | '?' => {
                self.open_line(key, "");
                Step::Nothing
            }
            'n' | 'N' => {
                self.push_jump(text, caret);
                self.jump(text, caret, key == 'N', times)
            }
            '*' | '#' => {
                self.push_jump(text, caret);
                self.search_word(text, caret, key == '*')
            }
            _ => match self.motion(text, caret, key, count, keys)? {
                Some((to, _)) => {
                    if !matches!(key, 'j' | 'k' | '$') {
                        self.column = None;
                    }
                    if matches!(key, 'G' | '%' | '{' | '}') {
                        self.push_jump(text, caret);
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
        register: Register,
        before_it: bool,
        times: usize,
    ) -> Step {
        if register.block {
            return self.paste_block(text, caret, &register.text, before_it);
        }
        let new = register.text.repeat(times.min(1000));
        self.column = None;
        if !register.lines {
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

pub(super) fn swap_case(c: char) -> String {
    if c.is_lowercase() {
        c.to_uppercase().collect()
    } else {
        c.to_lowercase().collect()
    }
}

/// Joins the line with `caret` and the `breaks` after it, one space where each was.
pub(super) fn join(text: &str, caret: usize, breaks: usize) -> Step {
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
