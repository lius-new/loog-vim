# Changelog

## 0.1.0

- Normal, Insert, Visual, Visual block and Replace modes: motions, operators, text
  objects, counts, undo.
- `.` and macros (`q` `@`), indenting and changing case, `Ctrl+A` `Ctrl+X`.
- `PageUp`, `PageDown`, `Shift` with the arrows, and `Ctrl+W` in Insert mode.
- Named registers and the system clipboard (`"+`).
- Searching (`/` `?` `n` `N` `*` `#`), `:` commands including `:s` with confirming, command history, saving and closing,
  and a vimrc with `:source`.
- Marks (also across files), `Ctrl+O` and `Ctrl+I`, panes and tabs, and `gd` `gr` `K` for
  the language server.
- Vim keys away from the text: the file tree, search results, menus, diffs and pages.
  `Ctrl+W` reaches the side bar and panels, and `:e` `:Ex` `:ls` `:term` `:action` reach
  the rest of Loog. Needs a Loog with the `navigate` key scope.
- The mode in the status bar opens a menu of options, and Loog's Settings page has
  entries for ignore case, smart case, highlight matches and the system clipboard.
- A block caret outside Insert mode, `zt` `zz` `zb`, `Ctrl+D` and `Ctrl+U`.
