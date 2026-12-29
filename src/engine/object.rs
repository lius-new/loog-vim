//! Brackets and text objects.

use super::*;

pub(super) fn pair_of(bracket: char) -> Option<(char, char)> {
    Some(match bracket {
        '(' | ')' | 'b' => ('(', ')'),
        '[' | ']' => ('[', ']'),
        '{' | '}' | 'B' => ('{', '}'),
        _ => return None,
    })
}

/// The closing bracket for the opening one at `at`.
pub(super) fn closing(text: &str, at: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (found, c) in text[at..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(at + found);
            }
        }
    }
    None
}

/// The opening bracket that is still open before `at`.
pub(super) fn opening(text: &str, at: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (found, c) in text[..at].char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                return Some(found);
            }
            depth -= 1;
        }
    }
    None
}

pub(super) fn matching(text: &str, at: usize) -> Option<usize> {
    let bracket = text[at..].chars().next()?;
    let (open, close) = pair_of(bracket)?;
    if bracket == open {
        closing(text, at, open, close)
    } else {
        opening(text, at, open, close)
    }
}

/// The range of `iw`, `a(`, `i"` and the like.
pub(super) fn text_object(
    text: &str,
    caret: usize,
    around: bool,
    object: char,
) -> Option<Range<usize>> {
    let (start, end) = (line_start(text, caret), line_end(text, caret));
    if matches!(object, 'w' | 'W') {
        if caret >= end {
            return None;
        }
        let big = object == 'W';
        let kind = class_at(text, caret, big);
        let mut from = caret;
        while from > start && class_at(text, before(text, from), big) == kind {
            from = before(text, from);
        }
        let mut to = caret;
        while to < end && class_at(text, to, big) == kind {
            to = after(text, to);
        }
        if around {
            let word = to;
            while to < end && blank_at(text, to) {
                to = after(text, to);
            }
            if to == word {
                while from > start && blank_at(text, before(text, from)) {
                    from = before(text, from);
                }
            }
        }
        return Some(from..to);
    }
    if matches!(object, '"' | '\'' | '`') {
        let quotes: Vec<usize> = text[start..end]
            .match_indices(object)
            .map(|(found, _)| start + found)
            .collect();
        let pair = quotes.chunks_exact(2).find(|pair| pair[1] >= caret)?;
        return Some(if around {
            pair[0]..pair[1] + 1
        } else {
            pair[0] + 1..pair[1]
        });
    }
    let (open, close) = pair_of(object)?;
    let from = if text[caret..].starts_with(open) {
        caret
    } else {
        opening(text, caret, open, close)?
    };
    let to = closing(text, from, open, close)?;
    Some(if around { from..to + 1 } else { from + 1..to })
}
