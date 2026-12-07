# rinch-code-editor

A Monaco-parity code editor component for the [rinch](https://github.com/joeleaver/rinch)
GUI framework. Drop it into an existing rinch application to get a real editor:
syntax highlighting, multi-cursor editing, undo, and (in progress) the full set
of Monaco features.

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

### Reaching in: go to line

An `EditorHandle` passed as the `handle` prop lets the application drive the
mounted editor — here, a jump to the line a build error names:

```rust
use rinch::prelude::*;
use rinch_code_editor::{CodeEditor, EditorHandle};

#[component]
fn Source() -> NodeHandle {
    let editor = EditorHandle::new();
    let jump = editor.clone();
    rsx! {
        div {
            button {
                // Lines and columns are zero-based: "line 12" is 11.
                onclick: move || { jump.set_cursor_at(11, 0); jump.focus(); },
                "error on line 12"
            }
            CodeEditor { text: "fn main() {}", language: "rust", handle: editor }
        }
    }
}
```

The line is centred if it was off screen and left where it is otherwise, as
Monaco's go-to-line does, and a jump asked for straight after mounting waits
for the first layout. `reveal_line` scrolls without moving the caret. A
collaborative session uses a `CollaborativeHandle` instead, which also records
this editor's edits for publication and replays a peer's.

### Tabs: one editor, several files

An `EditorDocument` is one open file: its text, undo history, selections,
language, and where it was scrolled to. Make one per file and switch the
mounted editor between them with `EditorHandle::set_document`:

```rust
use rinch::prelude::*;
use rinch_code_editor::{CodeEditor, EditorDocument, EditorHandle};

#[component]
fn Tabs() -> NodeHandle {
    let page = EditorDocument::new("<h1>{{ title }}</h1>", "html");
    let style = EditorDocument::new("h1 { color: teal; }", "css");
    let editor = EditorHandle::new();
    let (to_page, to_style) = (editor.clone(), editor.clone());
    let (page_tab, style_tab) = (page.clone(), style.clone());
    rsx! {
        div {
            button { onclick: move || to_page.set_document(&page_tab), "page.html" }
            button { onclick: move || to_style.set_document(&style_tab), "style.css" }
            CodeEditor { document: page, handle: editor }
        }
    }
}
```

Coming back to a tab gives back everything the user left in it — Ctrl+Z
undoes that file's last edit and no other's — and `EditorDocument::text`
reads any file, shown or not, for saving. A document is shown by one editor
at a time, and outlives the editor: one shown again after a remount comes
back as it was left. The editor's `read_only` and `theme` apply to whichever
document it shows.

### Find and replace

Every editor has Monaco's find widget built in, with no wiring. Ctrl+F opens
it (seeded from the selection, or the word at the caret); Ctrl+H, or
Ctrl+Alt+F on macOS where Cmd+H hides the app, opens it with the replace row.
Enter and Shift+Enter, F3 and Shift+F3, or Cmd+G step between matches, wrapping
at the ends; Escape closes it and gives the keyboard back to the text. Alt+C,
Alt+W and Alt+R toggle match case, whole word and regular expressions. In the
replace field Enter replaces the current match and Ctrl+Alt+Enter replaces all
of them, as one undo step. A regular-expression replacement may use `$1`, `$&`
and `$$`, and `\n` / `\t`. A read-only editor finds but doesn't replace.

The search itself lives in the model crate (`FindState`, `SearchQuery`,
`EditorModel::replace_ranges`), free of rinch, for anything that wants it
without the widget.

### Colours: light, dark, or yours

The `theme` prop takes an `EditorTheme`: `EditorTheme::dark()` (VS Code's
Dark+, the default) or `EditorTheme::light()` (Light+), or one of your own. It
is a signal, so following the application's light/dark switch is a write to it,
with no remount:

```rust
let theme = Signal::new(EditorTheme::light());
rsx! { CodeEditor { text: "fn main() {}", language: "rust", theme: theme } }
// later, from an event handler:
theme.set(EditorTheme::dark());
```

Every chrome colour also reads a CSS custom property first, so you can match
your own design tokens from any ancestor without a theme at all:

```css
.my-pane { --rce-background: var(--app-surface); --rce-selection: var(--app-accent-muted); }
```

The properties are `--rce-background`, `--rce-foreground`,
`--rce-gutter-background`, `--rce-line-number`, `--rce-current-line`,
`--rce-selection`, `--rce-caret`, `--rce-overflow-background`,
`--rce-overflow-foreground`, and for find and replace `--rce-find-match`,
`--rce-find-match-current`, `--rce-find-match-border`, `--rce-widget-background`,
`--rce-widget-foreground`, `--rce-widget-border`, `--rce-input-background`,
`--rce-toggle-active`, `--rce-toggle-active-border` and `--rce-error`. Token colours come only from the theme, with one
exception: a token whose theme colour is the theme's default foreground (plain
text, and in the built-in themes operators and punctuation) is drawn in
`--rce-foreground`, so overriding that property recolours them too.

## rinch is a *peer* dependency

This crate depends on `rinch`, and your application depends on `rinch` too.
That is a diamond, **not** a dependency cycle: `rinch` is upstream and never
refers back to this crate — the arrow only ever points from the editor *to*
rinch. The shape is exactly React ↔ a React component library: your app and the
component both depend on the framework; the framework depends on neither.

The one rule that keeps the diamond sound is that **your app and this crate must
resolve to the same `rinch` instance.** If they end up on two different versions
— or the same version from two different *sources* — Cargo treats them as
distinct crates and a `rinch::Signal` from one will not be the same type as from
the other. So:

- **We pin `rinch` by git rev, and your application names the same rev.**
  rinch is not on crates.io, so there is no version range to share; the rev
  printed in this repository's root `Cargo.toml` is the one to use, as the
  full 40-character hash (Cargo compares revs as written, so an abbreviated
  hash of the same commit is a second source). A
  `branch = "main"` and a `rev` of the same repository are two sources to Cargo,
  and Cargo will not `[patch]` one into the other (a patch must point to a
  different source), so matching the rev is the way to one instance. When you
  bump rinch, bump this crate to a commit that pins the same rinch rev.
- **We depend on `rinch` with no default features.** The editor never turns on
  a rendering backend; picking `desktop` or `web` is the application's
  decision, exactly as a peer dependency should behave.
- **We do not vendor or re-export rinch.** Bundling our own copy would fork the
  framework and break type identity.

If you see errors about mismatched `rinch` types, the cause is almost always two
`rinch` instances in the tree — check `cargo tree -d rinch`.

## The stack beneath this crate

The editor is the only crate here that depends on rinch. Everything hard sits in
three rinch-free crates below it, so the correctness-critical logic is testable
without a GUI:

- **`rinch-code-editor-buffer`** — rope text, multi-cursor selections, undo.
- **`rinch-code-editor-syntax`** — Monaco-compatible packed tokens, themes, and
  an optional tree-sitter backend.
- **`rinch-code-editor-model`** — the orchestration (one edit API over buffer +
  selections + history + highlighter) plus the monospace grid geometry and
  cursor motion.

## License

MIT OR Apache-2.0.
