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
        press(vim, &mut text, &mut caret, &key);
    }
    text.insert(caret, '|');
    text
}

/// Presses one key, and those it plays.
fn press(vim: &mut Vim, text: &mut String, caret: &mut usize, key: &str) {
    match vim.press(text, *caret, key) {
        Step::Change {
            mut edits,
            caret: to,
            ..
        } => {
            edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
            for (range, new) in edits {
                text.replace_range(range, &new);
            }
            *caret = to;
        }
        Step::Keys(keys) => {
            for key in keys {
                press(vim, text, caret, &key);
            }
        }
        _ => {}
    }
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

#[test]
fn visual_mode_takes_what_is_selected() {
    check("|one two", "vllld", "|two");
    check("one |two", "vby", "|one two");
    check("|one two", "veyP", "on|eone two");
    check("a|a\nbb\ncc", "Vjd", "|cc");
    check("|ab cd", "vlU", "|AB cd");
    check("|ab cd", "vlrx", "|xx cd");
    check("foo (b|ar) baz", "vi)d", "foo (|) baz");
    check("|one two", "vllodw", " |two");
    check("|one two", "yeveep", "on|e");
    check("|one two", "v<escape>x", "|ne two");
}

#[test]
fn a_selection_covers_both_ends() {
    let mut vim = Vim::default();
    vim.press("one two", 4, "v");
    vim.press("one two", 4, "l");
    assert_eq!(vim.selection("one two"), Some((4..6, false)));
    vim.press("one two", 6, "o");
    vim.press("one two", 4, "h");
    assert_eq!(vim.selection("one two"), Some((3..6, true)));
    vim.selected("one two", 0..0, false);
    assert_eq!(vim.mode, Mode::Normal);
    vim.selected("one two", 0..3, false);
    assert_eq!(vim.selection("one two"), Some((0..3, false)));
}

#[test]
fn registers_are_named_and_the_clipboard_is_asked_for() {
    check("|ab", "\"ayl\"_xP", "|ab");
    let mut vim = Vim::default();
    vim.press("one\r\ntwo", 0, "\"");
    vim.press("one\r\ntwo", 0, "+");
    vim.press("one\r\ntwo", 0, "y");
    vim.press("one\r\ntwo", 0, "y");
    assert_eq!(vim.take_copy().as_deref(), Some("one\n"));
    for key in ["\"", "+"] {
        vim.press("x", 0, key);
    }
    assert_eq!(vim.press("x", 0, "p"), Step::ReadClipboard);
    let Step::Change { edits, .. } = vim.pasted("x", 0, "yz") else {
        panic!("nothing pasted");
    };
    assert_eq!(edits, vec![(1..1, "yz".to_owned())]);
}

#[test]
fn z_and_half_pages_move_the_view() {
    let mut vim = Vim::default();
    vim.press("a\nb\nc\nd", 0, "z");
    vim.press("a\nb\nc\nd", 0, "t");
    assert_eq!(vim.take_reveal(), Some(Reveal::Top));
    vim.set_rows(4);
    let Step::Change { caret, .. } = vim.press("a\nb\nc\nd", 0, "ctrl+d") else {
        panic!("no move");
    };
    assert_eq!(caret, 4);
}

#[test]
fn searching_moves_marks_and_repeats() {
    check("|a foo b foo", "/foo<enter>", "a |foo b foo");
    check("|a foo b foo", "/foo<enter>n", "a foo b |foo");
    check("|a foo b foo", "/foo<enter>nn", "a |foo b foo");
    check("|a foo b foo", "?foo<enter>", "a foo b |foo");
    check("|foo food foo", "*", "foo food |foo");
    check("|a (b) c", "/(b)<enter>", "a |(b) c");
    let mut vim = Vim::default();
    run(&mut vim, "|ab AB", "/ab");
    assert_eq!(vim.marks("ab AB"), vec![0..2]);
    assert_eq!(vim.status().as_deref(), Some("/ab"));
    run(&mut vim, "|ab AB", "<enter>");
    vim.configure("set ignorecase");
    assert_eq!(vim.marks("ab AB"), vec![0..2, 3..5]);
    run(&mut vim, "|ab AB", ":noh<enter>");
    assert!(vim.marks("ab AB").is_empty());
}

#[test]
fn ex_commands_go_to_lines_substitute_and_ask_the_window() {
    check("|a\nb\nc", ":3<enter>", "a\nb\n|c");
    check("|aa\naa", ":s/a/b/<enter>", "|ba\naa");
    check("|aa\naa", ":%s/a/b/g<enter>", "bb\n|bb");
    check("|x=1", ":s/\\(x\\)=\\(1\\)/\\2=\\1/<enter>", "|1=x");
    check("a\n|b\nc", "Vj:s/$/;/<enter>", "a\nb;\n|c;");
    check("a/b|", ":s#/#\\r#<enter>", "|a\nb");
    for (line, asked) in [
        ("w", Window::Save),
        ("q", Window::Close),
        ("q!", Window::Discard),
        ("wq", Window::SaveAndClose),
        ("x", Window::SaveAndClose),
        ("wa", Window::SaveAll),
    ] {
        let mut vim = Vim::default();
        for key in std::iter::once(":".to_owned()).chain(line.chars().map(String::from)) {
            vim.press("", 0, &key);
        }
        assert_eq!(vim.press("", 0, "enter"), Step::Window(asked), "{line}");
    }
    let mut vim = Vim::default();
    run(&mut vim, "|", ":nope<enter>");
    assert_eq!(vim.status().as_deref(), Some("Not a command here: nope"));
}

#[test]
fn a_vimrc_sets_options_and_mappings() {
    let mut vim = Vim::default();
    let failed = vim.configure(
        "\" comment\nlet mapleader = \" \"\nset ic clipboard=unnamed\nnnoremap <leader>w :w<CR>\nimap jk dd",
    );
    assert_eq!(failed, 1);
    assert_eq!(vim.mapped(" "), Mapped::Wait);
    assert_eq!(
        vim.mapped("w"),
        Mapped::Keys(vec![":".into(), "w".into(), "enter".into()])
    );
    assert_eq!(vim.mapped("x"), Mapped::Pass);
    vim.mapped(" ");
    assert_eq!(vim.mapped("q"), Mapped::Keys(vec![" ".into(), "q".into()]));
    vim.press("ab", 0, "y");
    vim.press("ab", 0, "y");
    assert_eq!(vim.take_copy().as_deref(), Some("ab\n"));
}

#[test]
fn marks_come_back_and_capital_ones_remember_the_file() {
    check("a\n  b|c\nd", "maggj'a", "a\n  |bc\nd");
    check("a\n  b|c\nd", "magg`a", "a\n  b|c\nd");
    check("|a\nb\nc\nd", "jjmaggd'a", "|d");
    let mut vim = Vim::default();
    vim.set_file("/one");
    run(&mut vim, "x\ny|z", "mA");
    let kept = vim.take_marks().expect("kept");
    let mut later = Vim::default();
    later.restore_marks(&kept);
    later.set_file("/two");
    assert_eq!(later.press("", 0, "`"), Step::Nothing);
    assert_eq!(
        later.press("", 0, "A"),
        Step::Window(Window::Open {
            path: "/one".into(),
            line: 1,
            column: 1
        })
    );
}

#[test]
fn keys_that_are_the_applications_ask_for_its_commands() {
    for (keys, command) in [
        (&["g", "d"][..], "editor.go_to_definition"),
        (&["g", "r"], "editor.find_all_references"),
        (&["K"], "editor.hover"),
        (&["g", "t"], "pane.activate_next_item"),
        (&["ctrl+w", "v"], "pane.split_right"),
        (&["ctrl+w", "h"], "workspace.focus_left"),
        (&["ctrl+w", "ctrl+w"], "workspace.activate_next_pane"),
        (&["ctrl+o"], "pane.go_back"),
        (&[":", "v", "s", "enter"], "pane.split_right"),
    ] {
        let mut vim = Vim::default();
        let last = keys.iter().map(|key| vim.press("a", 0, key)).last();
        assert_eq!(last, Some(Step::Command(command)), "{keys:?}");
    }
    check("a\nb|c", "gg", "|a\nbc");
}

#[test]
fn dot_and_macros_play_keys_again() {
    check("|one two three", "dw.", "|three");
    check("|aaaa", "x3.", "|");
    check("|ab\nab", "cwxy<escape>j0.", "xy\nx|y");
    check("|a\nb\nc", "qqI- <escape>jq2@q", "- a\n- b\n-| c");
    check("|1 1 1", "qa<ctrl+a>wq@a@@", "2 2 |2");
}

#[test]
fn lines_are_indented_recased_and_numbers_counted() {
    check("|a\nb", ">>", "    |a\nb");
    check("|a\n  b\nc", ">j", "  |a\n    b\nc");
    check("    |a\n    b", "<j", "|a\nb");
    check("|a\nb", "Vj>", "    |a\n    b");
    check("|abc def", "gUiw", "|ABC def");
    check("|ABC", "guu", "|abc");
    check("|x -1 y", "<ctrl+a>", "x |0 y");
    check("|v009", "<ctrl+a>", "v01|0");
    check("|a\nb", "gJ", "a|b");
    check("|abc", "Rxy<escape>", "x|yc");
    check("|abc", "Rxy<backspace><escape>", "|xbc");
}

#[test]
fn text_objects_reach_paragraphs_sentences_and_tags() {
    check("a\n|b\n\nc", "dip", "|\nc");
    check("a\n|b\n\nc", "dap", "|c");
    check("One. Tw|o. Three.", "das", "One. |Three.");
    check("<a><b>x|y</b></a>", "dit", "<a><b>|</b></a>");
    check("<a><b>x|y</b></a>", "dat", "<a>|</a>");
    check("<in|t>", "di<", "<|>");
}

#[test]
fn a_visual_block_takes_columns() {
    check("|abc\ndef\nghi", "<ctrl+v>jjld", "|c\nf\ni");
    check("a|bc\ndef", "<ctrl+v>jr-", "a|-c\nd-f");
    check("|ab\ncd", "<ctrl+v>jy$p", "ab|a\ncdc");
    check("a|bc\ndef", "<ctrl+v>jD", "|a\nd");
    check("a|bc\ndef", "<ctrl+v>jlX", "|a\nd");
    // `O` changes sides, so that moving on widens the block to the left.
    check("ab|cd\nefgh", "<ctrl+v>jlOhd", "|a\ne");
    let mut vim = Vim::default();
    run(&mut vim, "|ab\ncd", "<ctrl+v>j");
    let Step::Change { .. } = vim.press("ab\ncd", 3, "I") else {
        panic!("inserting");
    };
    assert_eq!(vim.take_carets(), Some(vec![0, 3]));
    assert_eq!(vim.mode, Mode::Insert);
}

#[test]
fn searches_are_targets_questions_and_history() {
    check("|one two three", "d/three<enter>", "|three");
    check("|one two one two", "/two<enter>0dn", "|two one two");
    check("|a a a", ":%s/a/b/gc<enter>ynay", "b a |b");
    check("|a a a", ":%s/a/b/gc<enter>a", "b b |b");
    check("|a\nb", "/b<enter>gg/<up><enter>", "a\n|b");
    check("|a\nb\nc", "Gggjj<ctrl+o>", "|a\nb\nc");
}

#[test]
fn insert_mappings_leave_insert_mode() {
    let mut vim = Vim::default();
    assert_eq!(vim.configure("inoremap jk <Esc>\nset sw=2 noet"), 0);
    run(&mut vim, "|", "i");
    let step = vim.typed_escape("abjk", 4).expect("mapped");
    assert!(matches!(step, Step::Change { caret: 1, .. }));
    assert_eq!(vim.mode, Mode::Normal);
}

#[test]
fn page_keys_shift_arrows_and_ctrl_w_are_not_lost() {
    check("|a\nb\nc", "<pagedown>", "a\nb\n|c");
    check("a\nb\n|c", "<pageup>", "|a\nb\nc");
    check("|abcd", "<shift+right><shift+right>d", "|d");
    check("|one two", "A<ctrl+w><escape>", "one| ");
    check("|a\nb", "ji<ctrl+w><escape>", "|ab");
    let mut vim = Vim::default();
    run(&mut vim, "|abc", "v<ctrl+w>");
    assert_eq!(
        vim.press("abc", 0, "l"),
        Step::Command("workspace.focus_right")
    );
}

#[test]
fn commands_reach_the_rest_of_the_application() {
    let mut vim = Vim::default();
    let mut last = |line: &str| {
        for key in line.chars() {
            vim.press("", 0, &key.to_string());
        }
        vim.press("", 0, "enter")
    };
    assert_eq!(last(":Ex"), Step::Command("workspace.open_explorer"));
    assert_eq!(last(":ls"), Step::Command("workspace.show_open_tabs"));
    assert_eq!(
        last(":action workspace.open_settings"),
        Step::Run("workspace.open_settings".into())
    );
    assert_eq!(
        vim.configure("nnoremap <space>t <cmd>term<cr>"),
        0,
        "<cmd> is a : line"
    );
    let mut vim = Vim::default();
    run(&mut vim, "|", "<ctrl+w>");
    assert_eq!(vim.press("", 0, "h"), Step::Command("workspace.focus_left"));
}
