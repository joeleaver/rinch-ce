# rinch-ce

A Monaco-parity code editor for the [rinch](https://github.com/joeleaver/rinch)
GUI framework — text engine, syntax highlighting, view layer, and CRDT
collaborative editing, as a component you drop into a rinch application.

```rust
use rinch::prelude::*;
use rinch_code_editor::CodeEditor;

#[component]
fn App() -> NodeHandle {
    rsx! {
        CodeEditor {
            text: "fn main() {}",
            language: "rust",
        }
    }
}
```

## Building

```sh
git clone https://github.com/joeleaver/rinch-ce
cd rinch-ce
cargo build --release
```

That is the whole of it. `rinch` is not on crates.io, so it comes from git, pinned
by rev, as do the forked tree-sitter grammars. Cargo fetches all of them.

**Build in release.** Debug builds are usable but slow enough to change how the
editor feels, and the test suite runs in seconds under `--release` versus
minutes without it.

### Using it in your own application

Add the editor, and rinch at **the same rev** this repository pins (the
`rinch` entry in the root `Cargo.toml`):

```toml
[dependencies]
rinch-code-editor = { git = "https://github.com/joeleaver/rinch-ce", rev = "<a rinch-ce commit>", features = ["lang-rust"] }
rinch = { git = "https://github.com/joeleaver/rinch", rev = "<the rinch rev rinch-ce pins>", features = ["desktop"] }
```

Your application and this crate **must resolve to the same `rinch`** — same
source, same commit — or Cargo treats them as two different crates and a
`rinch::Signal` from one is not the same type as from the other. Naming the
same rev is what makes Cargo unify them into one. Copy the **full 40-character
hash** exactly: Cargo compares the rev as written, so an abbreviated hash of the
same commit is still a second source. A `branch` and a `rev` of the
same repository are two sources, and Cargo refuses a `[patch]` that would point
one at the other. So when you bump rinch, move to a rinch-ce commit that pins
the rinch rev you bump to (or send the bump here first). If you see
mismatched-type errors, run `cargo tree -d rinch`. See
[`crates/rinch-code-editor/README.md`](crates/rinch-code-editor/README.md) for
the full explanation of why rinch is a peer dependency.

rinch needs no `[patch]` of its own (its winit and vello forks are ordinary
dependencies, pinned by rev). An application that compiles a grammar for the web
(`wasm32-unknown-unknown`) does need this repository's `[patch.crates-io]` block
for the forked tree-sitter grammars, because a `[patch]` only takes effect from
the top-level workspace, plus a clang that can target `wasm32`. Copy the block
from the root `Cargo.toml`. A desktop build needs none of it.

### Building against a local rinch checkout

To test an unmerged rinch branch without editing the manifest, drop this in
`.cargo/config.toml` (gitignored):

```toml
[patch."https://github.com/joeleaver/rinch"]
rinch = { path = "../rinch/crates/rinch" }
rinch-core = { path = "../rinch/crates/rinch-core" }
```

Delete it to go back to the pinned rev. Please don't turn the manifest entries
back into path dependencies — that is what made this repo unbuildable for
anyone who had not also cloned rinch beside it.

## Layout

Only `rinch-code-editor` knows rinch exists. Everything correctness-critical
sits in three rinch-free crates below it, so it is testable without a GUI —
which is why the great majority of the ~400 tests live there.

| Crate | What it owns |
|---|---|
| `rinch-code-editor-buffer` | Rope text, multi-cursor selections, undo history |
| `rinch-code-editor-syntax` | Monaco-compatible packed tokens, themes, tree-sitter backend |
| `rinch-code-editor-model` | One edit API over buffer + selections + history + highlighter; monospace grid geometry; cursor motion |
| `rinch-code-editor` | The rinch component: DOM, virtualized rendering, input, overlays |
| `rinch-code-editor-collab` | CRDT document and presence over yrs / the y-sync protocol — **transport-agnostic**, speaks only bytes |

The dependency arrow only ever points downward, and `rinch-code-editor-collab`
is *not* a dependency of the view: an application is the only place that names
both. See [`crates/rinch-code-editor/README.md`](crates/rinch-code-editor/README.md)
for why rinch is a peer dependency and what breaks if two copies of it end up in
the tree.

## Running the demos

```sh
# The editor on its own — highlighting, virtualized scrolling, mouse, clipboard.
cargo run --release -p rinch-code-editor-desktop-demo

# Two editors sharing one CRDT document, in one process.
cargo run --release --bin collab-demo

# Remote presence rendering alone, driven by scripted peers.
cargo run --release --bin presence-demo
```

Collaborative editing across *processes*, over a real websocket — a reference
relay plus two clients. Three terminals:

```sh
cargo run --release -p rinch-code-editor-relay
cargo run --release -p rinch-code-editor-net-demo -- Ada --seed
cargo run --release -p rinch-code-editor-net-demo -- Grace
```

The relay is an ordinary `CollabDoc` with one session per client and no editor
attached — the collab crate never opens a socket, so the network lives entirely
in the example.

For the browser (`examples/code-editor-web`, which is outside the workspace and
carries its own lockfile):

```sh
cd examples/code-editor-web && trunk serve --port 8099
```

## Status

Working: rope buffer with multi-cursor editing and undo, tree-sitter
highlighting (11 languages, XML and SVG among them, each behind its own `lang-*` feature so you compile
in only the grammars you use; Jinja templates get their HTML highlighted too, though not the CSS or
JavaScript inside a template's `<style>` or `<script>`),
fixed-height vertical virtualization, horizontal
scrolling with caret reveal and drag auto-scroll, mouse selection with Monaco's
multi-click gestures, clipboard with Monaco's line semantics, caret blink, find
and replace (match case, whole word, regex, replace all as one undo step), and
collaborative editing with remote carets and name labels — in-process and over a
websocket.

Not yet: code folding, minimap, diagnostics, LSP, and IME composition (which is
[blocked upstream](https://github.com/joeleaver/rinch/issues/176)).

Design decisions follow Monaco unless rinch forces otherwise, and where they
deviate the reason is recorded next to the code.

## Grammar forks

tree-sitter grammars do not build for `wasm32-unknown-unknown` as published, so
ten of them are forked. [`grammar-patches/`](grammar-patches/) is the record of
what changed and why; `scripts/grammar-forks.sh` maintains the forks from
`grammar-patches/grammars.tsv`.

## License

MIT OR Apache-2.0, at your option.
