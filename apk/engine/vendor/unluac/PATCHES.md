# Vendored unluac-rs patches

`vendor/unluac` is a copy of the `unluac` crate (v1.4.5, MIT, upstream
<https://github.com/x3zvawq/unluac-rs>) with small local fixes required by real
PUBG Mobile Lua chunks. The crate is patched in via `[patch.crates-io]` in
`rust/Cargo.toml`.

Keep this file in sync when updating the vendored crate.

## 1. `SETLIST` batches that cannot be folded into table constructors

File: `src/ast/build/mod.rs`

The upstream HIR→AST lowering aborts with `residual table-set-list` when a
`SETLIST` batch survives constructor promotion. Real chunks with dynamic keys or
unusual register layouts hit this. The patch adds `lower_table_set_list`:

* fixed batches are lowered to plain index assignments
  (`base[start + i] = value`);
* batches with an expanding tail are captured with `_ENV.table.pack(...)` into a
  synthetic local and copied with a numeric `for` loop, preserving the exact
  value count including `nil`.

Two synthetic locals are allocated from the AST builder's
`next_synthetic_local` counter (the counter is now propagated into `AstModule`).

## 2. Continue-like gotos targeting loop condition blocks

File: `src/hir/analyze/structure/plan_body/syntax.rs`,
`loops.rs`, `plan_body.rs`

Upstream fails with `loop syntax block owns a planned label` when a labeled
condition block is consumed by loop-condition lowering. The patch:

* emits planned labels of condition blocks as real label statements at the top
  of the loop body (before the condition check), which is the continue-like
  semantics those labels encode;
* does the same for labels of blocks consumed from a loop's syntax/control
  region (for-loop call/increment partitions), appending them to the loop body;
* drops the now-unnecessary hard error in `consume_syntax_block`.

The `#[cfg(debug_assertions)]` label bookkeeping is updated accordingly.

## 3. Negative debug line values

File: `src/parser/dialect/lua53/parser.rs`

Some chunks store a sign-extended (negative) `i32` line value in the restored
debug info. Java unluac keeps the value as a signed int; the Rust port rejected
the whole file with `negative line info value ... is not valid`. Line values are
now clamped into `u32` range instead (debug-only information; decompiled code is
unaffected).

## 4. Output header branding

Files: `src/generate/emit/mod.rs`

The chunk comment emitted at the top of every generated file is fixed to:

```
-- decompiled by @WalsyanVexler
-- Channel @YARGI_LEAKS
```

The `-- dialect:` / `-- encoding:` lines, the `-- file: <path>` line and the
per-function `-- proto#...` comments are all suppressed: they leaked original
source paths and bloated the output.

## 5. Recovery ladder usage

`yargi-lua::decompile` additionally retries failed chunks with
`parse.ignore_debug = true` and then with
`generate.mode = GenerateMode::Permissive`, which turns the remaining structural
failures into valid Lua (diagnostic pseudocode only for the few protos that
cannot be structured). See `crates/yargi-lua/src/decompile.rs`.

## Updating

1. Replace the crate sources with the new upstream release.
2. Re-apply the patches above (the upstream code around them is stable across
   1.4.x).
3. `cargo test --workspace` and re-run `examples/decompile_corpus` on a real
   corpus before shipping.
