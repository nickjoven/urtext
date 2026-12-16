# urtext-web

The real `urtext` `Rat` / `normalize` / `regions` compiled to WebAssembly and
driven from a single self-contained `demo.html` (the wasm is base64-inlined, so
the file opens from `file://` on desktop or mobile — no server, no bundler).

Not a reimplementation: every value shown comes from the Rust crate via the
C-ABI in `src/lib.rs`.

## Rebuild

```
rustup target add wasm32-unknown-unknown      # once
make build                                    # builds the wasm, writes demo.html
```

Use `make build`, not a bare `cargo build`: rustc bakes absolute source paths
into the wasm, and the page is committed and published. The Makefile passes
`--remap-path-prefix` for the checkout and the cargo home, and `build.py`
refuses a wasm that still contains a build path.

Open `demo.html` in any browser. Two tabs: exact-rational evaluator
(reduction, exact decimal expansion with the repeating block, f64 contrast)
and document analysis (canonical bytes + typed regions with F3 lift).
