//! The built component, driven through Loog's extension host against a simulated window.
use loog_extension_host::{
    CommandContext, CommandRequest, ContextValue, DocumentChange, DocumentRef, DocumentView,
    Inbound, Instance, Limits, Runtime, WriteAction, WriteApplied, WriteGroup, WriteStatus,
};
use std::sync::Arc;
use wasmtime::component::Component;

fn instantiate() -> Instance {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../.work/client/extension.wasm"
    );
    let bytes = std::fs::read(path).expect("run `node scripts/build.mjs` first");
    let runtime = Runtime::new().unwrap();
    let component: Component = runtime.compile(&bytes).unwrap();
    runtime.instantiate(&component, Limits::default()).unwrap()
}

fn command(name: &str) -> Inbound {
    Inbound::RunCommand(CommandContext {
        call: 1,
        command: name.into(),
        snapshot: None,
        selections: vec![],
        selection_precondition: None,
    })
}

fn document(id: u64, text: &str) -> DocumentView {
    DocumentView {
        reference: DocumentRef {
            document: id,
            lifecycle: 1,
            path: "/project/a.txt".into(),
            language: "Text".into(),
            variant: None,
            version: 1,
        },
        text: Some(Arc::new(text.to_owned())),
    }
}

/// A window that makes the writes the guest asks for, in one document.
struct Window {
    instance: Instance,
    text: String,
    caret: usize,
    version: u64,
    /// The undo groups of the writes made, in order.
    groups: Vec<Option<WriteGroup>>,
    clipboard: String,
    /// The last selection written, `(start, end)`.
    selected: (usize, usize),
    /// How many selections the last write left.
    carets: usize,
    /// The ranges last marked.
    marked: Vec<(u64, u64)>,
    /// What was asked of the window besides edits, in order.
    asked: Vec<&'static str>,
}

impl Window {
    fn publish(&mut self) {
        let mut view = document(1, &self.text);
        view.reference.version = self.version;
        self.instance.put_documents(vec![view], &[]);
    }

    /// Presses `keys` and settles every write they lead to.
    fn press(&mut self, keys: &[&str]) {
        for key in keys {
            self.instance
                .deliver_hook("loog.vim.keys".into(), (*key).into());
        }
        self.instance.dispatch(&[]).unwrap();
        loop {
            let writes = self.instance.take_writes();
            if writes.is_empty() {
                return;
            }
            for (ticket, request) in writes {
                assert_eq!(
                    request.version, self.version,
                    "computed from the current text"
                );
                let mut selections = Vec::new();
                let mut clipboard = None;
                match request.action {
                    WriteAction::Change(change) => {
                        for edit in change.edits.iter().rev() {
                            let range = edit.range.start as usize..edit.range.end as usize;
                            self.text.replace_range(range, &edit.text);
                            self.version += 1;
                        }
                        self.groups.push(change.group);
                        // No selections asks only what the view shows.
                        if let Some(primary) = change.selections.first() {
                            self.caret = primary.range.start as usize;
                            self.selected = (self.caret, primary.range.end as usize);
                            self.carets = change.selections.len();
                            selections = change.selections;
                        }
                        self.publish();
                    }
                    WriteAction::Copy(text) => self.clipboard = text,
                    WriteAction::ReadClipboard => clipboard = Some(self.clipboard.clone()),
                    WriteAction::Highlight(ranges) => {
                        self.marked = ranges.iter().map(|r| (r.start, r.end)).collect();
                    }
                    WriteAction::Save => self.asked.push("save"),
                    WriteAction::Close => self.asked.push("close"),
                    WriteAction::SaveAndClose => self.asked.push("save and close"),
                    _ => panic!("not asked for here"),
                }
                self.instance.deliver_write(
                    ticket,
                    WriteStatus::Applied(WriteApplied {
                        version: self.version,
                        selections,
                        rows: 20,
                        top: 0,
                        clipboard,
                    }),
                );
                self.instance.dispatch(&[]).unwrap();
            }
        }
    }
}

#[test]
fn vim_captures_keys_and_edits_through_writes() {
    let mut window = Window {
        instance: instantiate(),
        text: "one two\n".into(),
        caret: 0,
        version: 1,
        groups: Vec::new(),
        clipboard: String::new(),
        selected: (0, 0),
        carets: 0,
        marked: Vec::new(),
        asked: Vec::new(),
    };
    window.publish();
    let opened = Inbound::DocumentOpened(document(1, &window.text).reference);
    window
        .instance
        .dispatch(&[opened, command("loog.vim.toggle")])
        .unwrap();
    let keys = |instance: &mut Instance| instance.take_context_keys().unwrap();
    let named = |keys: &[(String, ContextValue)], name: &str| {
        keys.iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v.clone())
    };
    let set = keys(&mut window.instance);
    assert_eq!(
        named(&set, "input.mode"),
        Some(ContextValue::Text("normal".into()))
    );
    assert_eq!(
        named(&set, "input.capture"),
        Some(ContextValue::Text("loog.vim.keys".into()))
    );
    window
        .instance
        .deliver_selection(Some(1), vec![(0, 0, false)]);
    window.instance.dispatch(&[]).unwrap();

    // Two keys at once: each waits for the write before it.
    window.press(&["d", "w", "x"]);
    assert_eq!(window.text, "wo\n");

    // Inserting opens one undo step, typing is left to the editor, Escape closes it.
    window.press(&["i"]);
    let set = keys(&mut window.instance);
    assert_eq!(
        named(&set, "input.mode"),
        Some(ContextValue::Text("insert".into()))
    );
    assert_eq!(named(&set, "input.capture"), None);
    // Typed in the editor itself.
    window.text.insert_str(0, "t");
    window.version += 1;
    window.publish();
    let change = DocumentChange {
        document: 1,
        lifecycle: 1,
        from_version: window.version - 1,
        to_version: window.version,
        edits: 1,
    };
    window
        .instance
        .dispatch(&[Inbound::DocumentChanged(change)])
        .unwrap();
    window
        .instance
        .deliver_selection(Some(1), vec![(1, 1, false)]);
    window.instance.dispatch(&[]).unwrap();
    window.press(&["escape"]);
    assert_eq!(window.caret, 0);
    assert_eq!(
        window.groups[window.groups.len() - 2..],
        [Some(WriteGroup::Open), Some(WriteGroup::Close)]
    );
    let set = keys(&mut window.instance);
    assert_eq!(
        named(&set, "input.mode"),
        Some(ContextValue::Text("normal".into()))
    );

    // Visual mode selects, the block caret stays, and a yank can go to the clipboard.
    window.press(&["v", "l"]);
    let set = keys(&mut window.instance);
    assert_eq!(
        named(&set, "input.mode"),
        Some(ContextValue::Text("visual".into()))
    );
    assert_eq!(
        named(&set, "input.caret"),
        Some(ContextValue::Text("block".into()))
    );
    assert_eq!(window.selected, (0, 2));
    window.press(&["\"", "+", "y"]);
    assert_eq!(window.clipboard, window.text[0..2]);
    assert_eq!(window.selected, (0, 0));
    let before = window.text.clone();
    window.press(&["\"", "+", "P"]);
    assert_eq!(window.text, format!("{}{before}", &before[0..2]));

    // A selection made with the pointer is one Vim can act on.
    window
        .instance
        .deliver_selection(Some(1), vec![(0, 2, false)]);
    window.instance.dispatch(&[]).unwrap();
    let set = keys(&mut window.instance);
    assert_eq!(
        named(&set, "input.mode"),
        Some(ContextValue::Text("visual".into()))
    );
    window.press(&["d"]);
    assert_eq!(window.text, before);

    // Searching marks the matches as it is typed, and Enter goes to the next one.
    let typed = |line: &str| -> Vec<String> { line.chars().map(String::from).collect() };
    let run = |window: &mut Window, line: &str| {
        let mut keys = typed(line);
        keys.push("enter".into());
        window.press(&keys.iter().map(String::as_str).collect::<Vec<_>>());
    };
    window.press(&["g", "g", "0"]);
    window.press(&["/", "w"]);
    assert!(!window.marked.is_empty(), "marked while typing");
    window.press(&["enter"]);
    assert_eq!(&window.text[window.caret..window.caret + 1], "w");
    run(&mut window, ":noh");
    assert!(window.marked.is_empty());

    // Substituting is one write; saving and closing are asked of the window.
    run(&mut window, ":%s/w/W/g");
    assert!(window.text.contains('W') && !window.text.contains('w'));
    run(&mut window, ":w");
    run(&mut window, ":q");
    run(&mut window, ":x");
    assert_eq!(window.asked, ["save", "close", "save and close"]);

    // The document sourced as a vimrc maps keys, and the mapping is remembered.
    window.text = "nnoremap Q :w<CR>\n".into();
    window.version += 1;
    window.publish();
    let change = DocumentChange {
        document: 1,
        lifecycle: 1,
        from_version: window.version - 1,
        to_version: window.version,
        edits: 1,
    };
    window
        .instance
        .dispatch(&[Inbound::DocumentChanged(change)])
        .unwrap();
    window
        .instance
        .deliver_selection(Some(1), vec![(0, 0, false)]);
    window.instance.dispatch(&[]).unwrap();
    run(&mut window, ":source");
    window.asked.clear();
    window.press(&["Q"]);
    assert_eq!(window.asked, ["save"]);

    // `.` and macros play keys again, and a visual block has a caret for each line.
    window.text = "abc\ndef\nghi\n".into();
    window.version += 1;
    window.publish();
    window
        .instance
        .dispatch(&[Inbound::DocumentChanged(DocumentChange {
            document: 1,
            lifecycle: 1,
            from_version: window.version - 1,
            to_version: window.version,
            edits: 1,
        })])
        .unwrap();
    window
        .instance
        .deliver_selection(Some(1), vec![(0, 0, false)]);
    window.instance.dispatch(&[]).unwrap();
    window.press(&["x", "."]);
    assert_eq!(window.text, "c\ndef\nghi\n");
    window.press(&["q", "a", "j", "x", "q", "@", "a"]);
    assert_eq!(window.text, "c\nef\nhi\n");
    window.press(&["g", "g", "ctrl+v", "j", "j"]);
    assert_eq!(window.carets, 3);
    window.press(&["d"]);
    assert_eq!(window.text, "\nf\ni\n");
    // `L` asks what the view shows, then goes to its last line.
    window.press(&["L"]);
    assert_eq!(window.caret, 3);

    // `imap jk <Esc>` is heard in what the editor was given.
    let retype = |window: &mut Window, text: &str| {
        window.text = text.into();
        window.version += 1;
        window.publish();
        window
            .instance
            .dispatch(&[Inbound::DocumentChanged(DocumentChange {
                document: 1,
                lifecycle: 1,
                from_version: window.version - 1,
                to_version: window.version,
                edits: 1,
            })])
            .unwrap();
    };
    retype(&mut window, "imap jk <Esc>\n");
    window.press(&[":", "s", "o", "u", "r", "c", "e", "enter", "g", "g", "i"]);
    for (text, at) in [("jimap jk <Esc>\n", 1), ("jkimap jk <Esc>\n", 2)] {
        retype(&mut window, text);
        window
            .instance
            .deliver_selection(Some(1), vec![(at, at, false)]);
        window.press(&[]);
    }
    assert_eq!(window.text, "imap jk <Esc>\n");

    // `gd` runs the application's command.
    window.press(&["g", "d"]);
    let calls: Vec<String> = window
        .instance
        .take_command_requests()
        .into_iter()
        .filter_map(|request| match request {
            CommandRequest::Call { command, .. } => Some(command),
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["host.editor.go_to_definition"]);

    // A capital mark in another file asks for that file to be opened.
    window.press(&["g", "g", "m", "A"]);
    let mut other = document(2, "elsewhere\n");
    other.reference.path = "/project/b.txt".into();
    let reference = other.reference.clone();
    window.instance.put_documents(vec![other], &[]);
    window
        .instance
        .dispatch(&[Inbound::DocumentOpened(reference)])
        .unwrap();
    window
        .instance
        .deliver_selection(Some(2), vec![(0, 0, false)]);
    for key in ["`", "A"] {
        window
            .instance
            .deliver_hook("loog.vim.keys".into(), key.into());
    }
    window.instance.dispatch(&[]).unwrap();
    let writes = window.instance.take_writes();
    let Some((_, request)) = writes.first() else {
        panic!("nothing asked");
    };
    let WriteAction::Open(place) = &request.action else {
        panic!("not asked to open");
    };
    assert_eq!((place.path.as_str(), place.line), ("/project/a.txt", 0));
}

/// The test above announces documents itself; Loog does it only for a package that asks.
/// Without this the extension never learns which document has the caret, and every key
/// it captures is dropped.
#[test]
fn the_manifest_asks_to_be_told_of_documents() {
    let manifest = include_str!("../../extension/manifest.json").replace([' ', '\r', '\n'], "");
    assert!(manifest.contains(r#""events""#));
    for event in ["document.open", "document.change", "document.close"] {
        assert!(
            manifest.contains(&format!(r#"{{"kind":"event","name":"{event}"}}"#)),
            "{event}"
        );
    }
}

#[test]
fn a_setting_wins_over_the_vimrc_and_takes_effect_at_once() {
    let mut instance = instantiate();
    instance.dispatch(&[command("loog.vim.toggle")]).unwrap();
    let status = |instance: &mut Instance| {
        instance
            .take_ui_snapshot()
            .map_or_else(String::new, |nodes| {
                nodes
                    .iter()
                    .filter_map(|node| node.component.as_ref())
                    .map(|component| format!("{component:?}"))
                    .collect()
            })
    };
    status(&mut instance);
    instance.put_settings([("loog.vim.ignore_case".to_owned(), "\"on\"".to_owned())].into());
    instance
        .dispatch(&[Inbound::SettingsChanged(vec![
            "loog.vim.ignore_case".into(),
        ])])
        .unwrap();
    assert!(status(&mut instance).contains("Ignore case: on in Settings"));
}
