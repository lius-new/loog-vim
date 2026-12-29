//! Brackets and text objects.

use super::*;

pub(super) fn pair_of(bracket: char) -> Option<(char, char)> {
    Some(match bracket {
        '(' | ')' | 'b' => ('(', ')'),
        '[' | ']' => ('[', ']'),
        '{' | '}' | 'B' => ('{', '}'),
        '<' | '>' => ('<', '>'),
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

/// The range of `iw`, `a(`, `ip`, `it` and the like, and whether it is whole lines.
pub(super) fn text_object(
    text: &str,
    caret: usize,
    around: bool,
    object: char,
) -> Option<(Range<usize>, bool)> {
    match object {
        'p' => paragraph(text, caret, around).map(|range| (range, true)),
        's' => sentence(text, caret, around).map(|range| (range, false)),
        't' => tag(text, caret, around).map(|range| (range, false)),
        _ => inline(text, caret, around, object).map(|range| (range, false)),
    }
}

/// The lines around the caret that are all blank or all not; `a` takes the blank ones
/// after as well.
fn paragraph(text: &str, caret: usize, around: bool) -> Option<Range<usize>> {
    if text.is_empty() {
        return None;
    }
    let blank = |line: usize| text[line..line_end(text, line)].trim().is_empty();
    let mut first = line_start(text, caret);
    let kind = blank(first);
    while let Some(previous) = previous_line(text, first).filter(|&l| blank(l) == kind) {
        first = previous;
    }
    let mut last = line_start(text, caret);
    while let Some(next) = next_line(text, last).filter(|&l| blank(l) == kind) {
        last = next;
    }
    if around {
        while let Some(next) = next_line(text, last).filter(|&l| blank(l) != kind) {
            last = next;
        }
    }
    Some(first..line_end(text, last))
}

/// From after one `.`, `!` or `?` to the next, within the paragraph.
fn sentence(text: &str, caret: usize, around: bool) -> Option<Range<usize>> {
    let within = paragraph(text, caret, false)?;
    let part = &text[within.clone()];
    let mut start = 0;
    let mut characters = part.char_indices().peekable();
    while let Some((at, c)) = characters.next() {
        let ends = matches!(c, '.' | '!' | '?' | '。' | '！' | '？')
            && characters
                .peek()
                .is_none_or(|(_, next)| next.is_whitespace() || !c.is_ascii());
        if !ends {
            continue;
        }
        let end = at + c.len_utf8();
        let blank = part[end..].len() - part[end..].trim_start().len();
        if caret < within.start + end + blank {
            let end = if around { end + blank } else { end };
            return Some(within.start + start..within.start + end);
        }
        start = end + blank;
    }
    Some(within.start + start..within.end)
}

/// The element around the caret: `it` is what is between its tags, `at` takes them too.
fn tag(text: &str, caret: usize, around: bool) -> Option<Range<usize>> {
    let mut open: Vec<(&str, usize, usize)> = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let end = start + text[start..].find('>')? + 1;
        at = end;
        let inside = &text[start + 1..end - 1];
        if inside.starts_with(['!', '?']) || inside.ends_with('/') {
            continue;
        }
        let closing = inside.strip_prefix('/');
        let name = closing
            .unwrap_or(inside)
            .split(char::is_whitespace)
            .next()
            .unwrap_or_default();
        if closing.is_none() {
            open.push((name, start, end));
            continue;
        }
        // Tags left open, such as `<br>`, are passed over.
        let Some(index) = open.iter().rposition(|(n, ..)| *n == name) else {
            continue;
        };
        let (_, from, body) = open[index];
        open.truncate(index);
        // The first to close around the caret is the innermost.
        if from <= caret && caret < end {
            return Some(if around { from..end } else { body..start });
        }
    }
    None
}

fn inline(text: &str, caret: usize, around: bool, object: char) -> Option<Range<usize>> {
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
