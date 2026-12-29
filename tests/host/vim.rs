//! The built component, driven through Loog's extension host against a simulated window.
use loog_extension_host::{
    CommandContext, ContextValue, DocumentChange, DocumentRef, DocumentView, Inbound, Instance,
    Limits, Runtime, WriteAction, WriteApplied, WriteGroup, WriteStatus,
};
use std::sync::Arc;
use wasmtime::component::Component;

fn instantiate() -> Instance {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.work/client/extension.wasm");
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
            let Some((ticket, request)) = writes.into_iter().next() else {
                return;
            };
            assert_eq!(request.version, self.version, "computed from the current text");
            let WriteAction::Change(change) = request.action else {
                panic!("only changes are asked for here");
            };
            for edit in change.edits.iter().rev() {
                let range = edit.range.start as usize..edit.range.end as usize;
                self.text.replace_range(range, &edit.text);
                self.version += 1;
            }
            self.caret = change.selections[0].range.start as usize;
            self.groups.push(change.group);
            self.publish();
            self.instance.deliver_write(
                ticket,
                WriteStatus::Applied(WriteApplied {
                    version: self.version,
                    selections: change.selections,
                }),
            );
            self.instance.dispatch(&[]).unwrap();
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
    };
    window.publish();
    let opened = Inbound::DocumentOpened(document(1, &window.text).reference);
    window
        .instance
        .dispatch(&[opened, command("loog.vim.toggle")])
        .unwrap();
    let keys = |instance: &mut Instance| instance.take_context_keys().unwrap();
    let named = |keys: &[(String, ContextValue)], name: &str| {
        keys.iter().find(|(key, _)| key == name).map(|(_, v)| v.clone())
    };
    let set = keys(&mut window.instance);
    assert_eq!(named(&set, "input.mode"), Some(ContextValue::Text("normal".into())));
    assert_eq!(
        named(&set, "input.capture"),
        Some(ContextValue::Text("loog.vim.keys".into()))
    );
    window.instance.deliver_selection(Some(1), vec![(0, 0, false)]);
    window.instance.dispatch(&[]).unwrap();

    // Two keys at once: each waits for the write before it.
    window.press(&["d", "w", "x"]);
    assert_eq!(window.text, "wo\n");

    // Inserting opens one undo step, typing is left to the editor, Escape closes it.
    window.press(&["i"]);
    let set = keys(&mut window.instance);
    assert_eq!(named(&set, "input.mode"), Some(ContextValue::Text("insert".into())));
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
    window.instance.deliver_selection(Some(1), vec![(1, 1, false)]);
    window.instance.dispatch(&[]).unwrap();
    window.press(&["escape"]);
    assert_eq!(window.caret, 0);
    assert_eq!(
        window.groups[window.groups.len() - 2..],
        [Some(WriteGroup::Open), Some(WriteGroup::Close)]
    );
    let set = keys(&mut window.instance);
    assert_eq!(named(&set, "input.mode"), Some(ContextValue::Text("normal".into())));
}
