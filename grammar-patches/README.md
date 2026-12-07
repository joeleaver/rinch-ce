# Grammar forks

tree-sitter grammars do not build for `wasm32-unknown-unknown` as published. We
carry small forks that fix that, and we maintain them ourselves rather than
upstreaming — so this directory, not a set of open PRs, is the record of what we
changed and why.

`grammars.tsv` is the source of truth. `scripts/grammar-forks.sh` reads it.

## Why the patches are needed

`wasm32-unknown-unknown` is the bare target: no libc, so no `<stdlib.h>`.
tree-sitter handles this by shipping a minimal freestanding header set in the
`tree-sitter-language` crate, which publishes its path as build metadata
(`DEP_TREE_SITTER_LANGUAGE_WASM_HEADERS`, via its `links` key).

Almost no grammar reads it. That is the whole fix for seven of the eleven.

Two needed more, because the header set was *minimal* up to tree-sitter-language
0.1.7 — `string.h` declared only `memcpy` and `strlen`, `wctype.h` only
`iswalpha`, `ctype.h` only `isprint`, and there was no `wchar.h` at all. From
0.1.9 the headers declare all of these (and tree-sitter 0.27's wasm libc defines
them), so the C substitutions below are no longer needed; they are exact, so
they stay until the next rebase of those forks drops them:

| Fork | Change |
|---|---|
| rust, typescript, javascript, json, toml, yaml | read the header path in `build.rs` |
| jinja | that, plus a dependency on `tree-sitter-language`: the published crate depends on the `tree-sitter` runtime instead, and the header path only reaches the build scripts of direct dependents |
| xml | read the header path, and include `<wchar.h>` in the shared scanner header for `wchar_t`, which glibc leaks through `<wctype.h>` and the freestanding headers do not |
| css | read the header path, and stop compiling `tree-sitter-language`'s `wasm-src` C files (see the allocator, below) |
| html | that, plus `strncpy` → `memcpy` and an ASCII `towupper` |
| markdown | stop compiling `wasm-src` in `build.rs`, as css; drop a dead `#include <wchar.h>`, add ASCII `isdigit`/`towlower`/`strcmp` |

Every C substitution is exact rather than approximate, and each is guarded by
`#if defined(__wasm32__) && !defined(__wasi__) && !defined(__EMSCRIPTEN__)` so
other targets keep using the libc implementations:

- `strncpy` → `memcpy` in html: `name_length` never exceeds the source length,
  so `strncpy`'s null-padding path was unreachable and the two are equivalent.
- The case folds are ASCII-only, and every call site folds ASCII — HTML tag
  names, the `script`/`style` end delimiters, ordered-list digits, and a
  markdown HTML-tag lookup table.

## Separately: the allocator

Getting a grammar to *compile* is not the whole story. Up to 0.26, tree-sitter's
wasm libc (the `stdio.c`, `stdlib.c` and `string.c` that `tree-sitter-language`
advertised as `wasm-src`) had a bump allocator that was never initialized on this
target and corrupted memory, silently, above roughly 32 KB of input; this crate
installed a Rust-backed allocator to work around it. tree-sitter 0.27 ships its
own wasm libc and forwards C allocation to Rust's global allocator, and
`tree-sitter-language` 0.1.9 turned the `wasm-src` files into a hard `#error`
that stops the 0.26 runtime. So this workspace needs tree-sitter 0.27 or newer,
no grammar may compile `wasm-src` (published css and markdown did), and the
test suite keeps a deliberately oversized parse as the canary. Do not shrink it:
anything smaller passed even when the old bug was present.

## Updating

```sh
./scripts/grammar-forks.sh check                    # what is behind
./scripts/grammar-forks.sh update tree-sitter-rust  # rebase patch onto the latest tag
./scripts/grammar-forks.sh verify                   # build every grammar for wasm32
```

`update` branches from the **tag matching the published crates.io version**,
never `master`, so the patched crate stays exactly the version cargo resolves.
It re-extracts the patch against the new base, verifies the wasm build, and only
then pushes.

If a patch stops applying, upstream changed the build script or scanner. The
script stops and tells you where the checkout is; fix it by hand, then
re-extract with the command it prints.

Note that after any force-push to a fork, `cargo update -p <crate>` is required
— cargo will otherwise keep building the previous cached git checkout, which
looks exactly like the fix not working.
