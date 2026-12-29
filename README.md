# Vim

Vim's Normal, Insert and Visual modes for Loog. **Vim: Toggle** turns it on and off; it stays that
way the next time Loog starts. The status bar shows the mode,
and the caret is a block outside Insert mode.

| Kind | Keys |
| --- | --- |
| Move | `h` `j` `k` `l`, `w` `b` `e` `W` `B` `E`, `0` `^` `$`, `+` `-`, `gg` `G`, `f` `F` `t` `T` `;` `,`, `%`, `{` `}` |
| Operators | `d` `c` `y` with a motion or `iw` `aw` `i(` `a{` `i"` and the like; `dd` `cc` `yy` |
| Change | `x` `X` `s` `S` `D` `C` `Y` `r` `~` `J` `p` `P` |
| Insert | `i` `a` `I` `A` `o` `O`, `Escape` or `Ctrl+[` |
| Visual | `v` `V`; then a motion or text object, `o`, `d` `x` `c` `s` `y` `D` `C` `Y` `p` `r` `~` `u` `U` `J` |
| Registers | `"a`–`"z`, `"+` or `"*` for the system clipboard, `"_` to keep nothing |
| View | `zt` `zz` `zb`, `Ctrl+D` `Ctrl+U` |
| Search | `/` `?`, `n` `N`, `*` `#`, with the matches marked |
| Commands | `:w` `:wa` `:q` `:q!` `:wq` `:x`, `:12` `:$`, `:s` `:%s` `:1,5s` (flags `g` `i`), `:noh` `:set` `:map` `:source` |
| Marks | `ma` then `'a` `` `a `` (also `d'a`); `mA`–`mZ` also remember the file |
| Jump back | `Ctrl+O` `Ctrl+I` |
| Panes and tabs | `Ctrl+W` then `h` `j` `k` `l` `w` `v` `s` `c`; `gt` `gT`; `:sp` `:vs` `:close` `:bn` `:bp` |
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

## vimrc

Loog does not let an extension read your home folder, so open your vimrc in Loog and type
`:source`. It is kept and applied every time Vim starts, until you source another. Understood:

- `set` with `ignorecase`, `smartcase`, `hlsearch`, `clipboard=unnamed` or `unnamedplus`,
  and their `no` forms
- `let mapleader`
- `map` `noremap` `nmap` `nnoremap` `vmap` `vnoremap` `xmap` `xnoremap`

Mappings are never applied again to what they produce. A mapping that another one starts
with wins at once; there is no timeout. Insert mode mappings (such as `imap jk <Esc>`) and
most `ctrl+` keys cannot be mapped. The status bar says how many lines were not understood.


Not there yet: Visual block (`Ctrl+V` stays paste), `.`, marks, macros, `>` `<`
indentation, searching as the target of an operator (`d/x`), confirming substitutions, and
moving through command history.

`Ctrl+O` and `Ctrl+I` go through Loog's own history of places, which does not record every
Vim jump. A mark keeps its line number, so lines added above it move what it points at. A
marked file opens only when it is in one of the window's folders.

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
