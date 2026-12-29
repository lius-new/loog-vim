use super::*;

/// Presses `keys` one by one; `<name>` is a key by name. `|` marks the caret.
fn run(vim: &mut Vim, marked: &str, keys: &str) -> String {
    let mut caret = marked.find('|').expect("a caret");
    let mut text = marked.replacen('|', "", 1);
    let mut rest = keys;
    while !rest.is_empty() {
        let named = rest.strip_prefix('<').and_then(|r| r.split_once('>'));
        let key = match named {
            Some((name, tail)) => {
                rest = tail;
                name.to_owned()
            }
            None => {
                let c = rest.chars().next().unwrap();
                rest = &rest[c.len_utf8()..];
                c.to_string()
            }
        };
        if let Step::Change {
            edits, caret: to, ..
        } = vim.press(&text, caret, &key)
        {
            for (range, new) in edits {
                text.replace_range(range, &new);
            }
            caret = to;
        }
    }
    text.insert(caret, '|');
    text
}

#[track_caller]
fn check(before: &str, keys: &str, after: &str) {
    assert_eq!(run(&mut Vim::default(), before, keys), after, "{keys}");
}

#[test]
fn motions_move_by_character_word_line_and_search() {
    check("|one two", "l", "o|ne two");
    check("one tw|o", "l", "one tw|o");
    check("|one, two", "w", "one|, two");
    check("|one, two", "W", "one, |two");
    check("|one two", "e", "on|e two");
    check("one |two", "b", "|one two");
    check("|one\n\ntwo", "w", "one\n|\ntwo");
    check("lon|ger\nab\nlonger", "j", "longer\na|b\nlonger");
    check("lon|ger\nab\nlonger", "jj", "longer\nab\nlon|ger");
    check("  |ab cd", "$", "  ab c|d");
    check("  ab c|d", "^", "  |ab cd");
    check("a\nb\n  |c\n", "gg", "|a\nb\n  c\n");
    check("|a\nb\n  c\n", "G", "a\nb\n  |c\n");
    check("|a\nb\nc", "2G", "a\n|b\nc");
    check("|a.b.c", "f.;", "a.b|.c");
    check("|a.b.c", "t.;", "a.|b.c");
    check("|if (a) {}", "%", "if (a|) {}");
    check("|a\nb\n\nc", "}", "a\nb\n|\nc");
    check("中|文 字", "w", "中文 |字");
}

#[test]
fn operators_delete_change_and_yank() {
    check("|one two three", "dw", "|two three");
    check("|one two three", "2dw", "|three");
    check("one |two\nnext", "dw", "one| \nnext");
    check("|one two", "cwx<escape>", "|x two");
    check("a |bc d", "dt ", "a | d");
    check("ab|cd", "D", "a|b");
    check("a\n|b\nc", "dd", "a\n|c");
    check("a\nb\n|c", "dd", "a\n|b");
    check("a\nb\n|c\n", "dd", "a\n|b\n");
    check("|a\nb\nc", "dj", "|c");
    check("|a\nb\nc", "2dd", "|c");
    check("a\n  |foo\nc", "ccx<escape>", "a\n  |x\nc");
    check("f(a, |b) end", "di(", "f(|) end");
    check("say \"h|i\" now", "ca\"yo<escape>", "say y|o now");
    check("one tw|o three", "daw", "one |three");
    check("abc|d", "x", "ab|c");
    check("|abc", "3~", "AB|C");
    check("|abc", "2rz", "z|zc");
    check("|a\n  b\nc", "J", "a| b\nc");
}

#[test]
fn what_was_taken_is_put_back_with_p() {
    check("|a\nb", "yyp", "a\n|a\nb");
    check("|a\nb", "ddp", "b\n|a");
    check("a\n|b", "yyP", "a\n|b\nb");
    check("|one two", "dwep", "twoone| ");
    check("|a\r\nb", "yyp", "a\r\n|a\r\nb");
}

#[test]
fn insert_mode_opens_a_step_and_escape_closes_it() {
    let mut vim = Vim::default();
    assert!(matches!(
        vim.press("ab", 0, "a"),
        Step::Change {
            caret: 1,
            group: Some(Group::Open),
            ..
        }
    ));
    assert_eq!(vim.mode, Mode::Insert);
    assert!(matches!(
        vim.press("ab", 1, "escape"),
        Step::Change {
            caret: 0,
            group: Some(Group::Close),
            ..
        }
    ));
    assert_eq!(vim.mode, Mode::Normal);
    check("  a|b", "ox<enter>y<escape>", "  ab\n  x\n|y");
    check("  a|b", "Ox<escape>", "  |x\n  ab");
    check("ab|c", "Ax<backspace><escape>", "ab|c");
    assert_eq!(Vim::default().press("", 0, "u"), Step::Undo(1));
    assert_eq!(Vim::default().press("", 0, "ctrl+r"), Step::Redo(1));
}

#[test]
fn keys_that_make_no_command_change_nothing() {
    check("a|bc", "zq", "a|bc");
    check("a|bc", "d<escape>x", "a|c");
    check("|", "xddpjkwb$G", "|");
}
