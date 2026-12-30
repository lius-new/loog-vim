# Vim

Vim's Normal, Insert, Visual, Visual block and Replace modes for Loog. **Vim: Toggle** turns it on and off; it stays that
way the next time Loog starts. The status bar shows the mode,
and the caret is a block outside Insert mode.

| Kind | Keys |
| --- | --- |
| Move | `h` `j` `k` `l`, `w` `b` `e` `W` `B` `E`, `0` `^` `$`, `+` `-`, `gg` `G`, `H` `M` `L`, `f` `F` `t` `T` `;` `,`, `%`, `{` `}` |
| Operators | `d` `c` `y` `>` `<` `=` `gu` `gU` `g~` with a motion, a search or a text object; doubled for lines |
| Text objects | `iw` `aw`, quotes, `()` `[]` `{}` `<>`, `ip` `is` `it` and their `a` forms |
| Change | `x` `X` `s` `S` `D` `C` `Y` `r` `R` `~` `J` `gJ` `p` `P`, `Ctrl+A` `Ctrl+X` |
| Insert | `i` `a` `I` `A` `o` `O`, `Escape` or `Ctrl+[`; `Ctrl+W` deletes the word before the caret |
| Visual | `v` `V` `Ctrl+V` `gv`; then a motion or text object, `o`, `d` `x` `c` `s` `y` `D` `C` `Y` `p` `r` `~` `u` `U` `J` `>` `<` `=`; in a block also `I` `A` `O`, with `D` and `C` to the ends of its lines |
| Repeat | `.`, `qa` … `q`, `@a` `@@` |
| Registers | `"a`–`"z`, `"+` or `"*` for the system clipboard, `"_` to keep nothing |
| View | `zt` `zz` `zb`, `Ctrl+D` `Ctrl+U`, `PageUp` `PageDown`; `Shift` with a moving key selects |
| Search | `/` `?`, `n` `N`, `*` `#`, with the matches marked; `d/x` |
| Commands | `:w` `:wa` `:q` `:q!` `:wq` `:x`, `:12` `:$`, `:s` `:%s` `:1,5s` (flags `g` `i` `c`), `:noh` `:set` `:map` `:source`; `Up` `Down` for earlier lines |
| Marks | `ma` then `'a` `` `a `` (also `d'a`); `mA`–`mZ` also remember the file |
| Jump back | `Ctrl+O` `Ctrl+I` |
| Panes and tabs | `Ctrl+W` then `h` `j` `k` `l` `w` `v` `s` `c`; `gt` `gT`; `:sp` `:vs` `:close` `:bn` `:bp` `:ls` `:b` |
| The rest of Loog | `Ctrl+W` `h` `j` `k` `l` past the last pane reaches the side bar, panels and Source Control; `:e` `:Ex` `:term` `:grep` `:copen` `:Git`; `:action <command id>` |
| Away from the text | `j` `k` `h` `l` `gg` `G` `Ctrl+D` `Ctrl+U`, `Enter` or `o` to open, `m` for the menu, `q` or `Escape` back, `:` commands, `/` search |

Away from the text means the file tree, search results, menus, diffs, the panels and Loog's
own pages. Mappings written `<cmd>action workspace.toggle_terminal<cr>` reach the same
commands from the editor. The terminal keeps every key for the shell; `` Ctrl+` `` leaves it.
| Language server | `gd` `gD` `gy` `gI` `gr` `K` |
| History | `u` `Ctrl+R` |

Counts work before a command and before a motion. One insert, from `i` to `Escape`, is one
undo step.

Text selected with the pointer starts Visual mode. `y` and `p` use Vim's own register;
the system clipboard is `"+`, unless the vimrc says `set clipboard=unnamed`.

## Status bar

The mode (or the command being typed) stands at the left of the status bar. Pressing it opens
a menu: ignore case, smart case, highlight matches and the system clipboard, which are kept
above what the vimrc says; clearing the highlight; using the current file as the vimrc or
forgetting it; and turning Vim off (turn it on again with "Vim: Toggle").

## Settings

Loog's Settings page has a Vim entry for ignore case, smart case, highlight matches and the
system clipboard. Each is *From vimrc* until you set it; *On* or *Off* wins over the vimrc
and the status bar menu.

## vimrc

Loog does not let an extension read your home folder, so open your vimrc in Loog and type
`:source`. It is kept and applied every time Vim starts, until you source another. Understood:

- `set` with `ignorecase`, `smartcase`, `hlsearch`, `clipboard=unnamed` or `unnamedplus`,
  and their `no` forms
- `set` with `shiftwidth`, `expandtab` and `noexpandtab`; without them `>` `<` follow the
  indentation the file already has
- `imap` `inoremap` of typed characters to `<Esc>`, such as `imap jk <Esc>`
- `let mapleader`
- `map` `noremap` `nmap` `nnoremap` `vmap` `vnoremap` `xmap` `xnoremap`

Mappings are never applied again to what they produce. A mapping that another one starts
with wins at once; there is no timeout. The status bar says how many lines were not
understood.

Differences from Vim:

- Insert mode is typed into Loog's editor. The only Insert mappings are those that leave it,
  and `.` and macros repeat what was typed as it reads when the insert ends, not every key.
- Only the `ctrl+` keys listed above reach Vim; mapping others does nothing.
- Visual block has no `$`-ragged insert, and typing over several lines uses Loog's carets.
- `=` leaves the lines selected after asking the language's formatter.
- A mark follows its line's text when lines are added above; a changed line keeps the
  line number. A marked file opens only when it is in one of the window's folders.
- Past the jumps Vim made, `Ctrl+O` and `Ctrl+I` go on through Loog's own history.

Patterns are written Vim's usual way (`\<` `\>` `\(` `\)` `\|` `\+`); Vim's other
special atoms are not supported.

## Build

Needs Rust with the `wasm32-unknown-unknown` target, and Node. Nothing else.

```sh
node scripts/build.mjs   # dist/loog.vim-<version>-any.loogext
node scripts/test.mjs    # builds, then runs the engine tests
```

Then **Import Extension** in Loog and choose the `.loogext`. Loog 0.3.314 or later is
needed, for `loog:editor/write`, key capture and the block caret. It asks to use the clipboard, to
read and save files and to run application commands.

`wit/` is a copy of the extension interface the component is built against; copy it again
when Loog changes it. To also run the built component in Loog's real extension host, give
`test.mjs` a checkout in `LOOG_SOURCE`.

## Release

Raise `version` in `extension/manifest.json` and `Cargo.toml`, add an entry to `CHANGELOG.md`, then
push the tag `v<version>`. The release workflow builds the package, publishes it as a
GitHub release and opens a pull request on the registry. It needs the repository secret
`REGISTRY_TOKEN`.

## Layout

| Path | What it is |
| --- | --- |
| `extension/` | what the package holds as written: manifest, icon, key rules |
| `src/engine/` | Vim itself, with no host in it: commands, operators, motions, text objects |
| `src/guest/` | the engine wired to Loog: documents and caret, keys, writes, the mode |
| `wit/` | copy of Loog's extension interface |
| `scripts/` | build, pack, test and registry registration |
| `tools/componentize/` | turns the built module into a component |
| `tests/host/` | the component in Loog's extension host; needs a Loog checkout |

The connections to Loog are key capture (`input.capture`), `loog:input/hooks`,
`loog:editor/selection`, `loog:editor/write` and the caret shape (`input.caret`).

License: MIT OR Apache-2.0.
