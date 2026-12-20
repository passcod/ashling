# Layered editor proof of concept: plan

Build the smallest editor that proves the layer model: a Rust core holding the model, compiled to WebAssembly, behind a CodeMirror 6 front end.
The behaviour is in the specs: [LYR](../../specs/layers/layers.md), [STK](../../specs/layers/stack.md), [LST](../../specs/layers/states.md), [BRN](../../specs/layers/branches.md), [EDT](../../specs/editing/editing.md), [REV](../../specs/editing/reverting.md), [DOC](../../specs/document/document.md).
The reasoning behind them is in the [working doc](../../working-docs/layered-editor-poc/working-doc.md).

## Architecture

- `crates/core`: the model, in pure Rust with no WebAssembly or browser dependencies. Layers, areas, the stack, projection, overlap, computability, states, typing and grouping, edit history, reverts, forks and replay, the operation log, export. Nearly all testing happens here, including property tests for the composition, overlap and replay invariants.
- `crates/wasm`: thin bindings exposing the core to JavaScript, converting at the boundary and nothing more. Data types crossing the boundary derive their TypeScript declarations with tsify, so exported functions' signatures are typed as well as the data.
- `web/`: TypeScript, Vite, npm, oxlint, type-checked with the TypeScript 7 compiler wherever it can be. CodeMirror 6 for the text; Solid for everything else (layer list, states, new-layer, declare-area, revert, preview and fork controls).
- The core is the source of truth and CodeMirror a view of its projection. CodeMirror reports changes as replaced ranges in the projected text; the core records them in the active layer, or refuses them when the document isn't editable, and returns the new projection and markings. Typed changes may be applied optimistically in CodeMirror and reconciled with the core's answer.
- Positions cross the boundary as offsets in the projected text. The core maps them to atoms; atom ids never leave the core.
- Markings become CodeMirror decorations: marks over ranges, widgets for zero-width markers. The cursor side at a floating boundary maps onto CodeMirror's side association for positions and widgets.
- The core produces and consumes the operation log but stores nothing. The front end appends the log to IndexedDB as operations happen and replays it on load.

### Building the bindings

Cargo builds `crates/wasm` for the WebAssembly target, then the `wasm-bindgen` CLI generates the glue and declarations for plain browser modules (`--target web`, explicit initialisation). No packaging tool, no Vite plugin. The `just` recipe reads the `wasm-bindgen` version from `Cargo.lock` and refuses to run with a mismatched CLI. During development a file watcher rebuilds the bindings when Rust changes, and the Vite dev server reloads the front end.

## Model design

- **Anchoring by atom ids.** Every inserted character gets a permanent id; deletion leaves a tombstone. Area bounds reference atoms, so they survive edits elsewhere, toggling and replay, and deleted text stays addressable for history and reverts. Because the document starts empty and every character comes from some area, every atom has an originating area.
- **Projection** walks the stack with each layer's state. Markings are a second output of the same walk: ranges in the projected text, and zero-width positions for empty outputs. Export uses the same walk without markings.
- **Overlap** comes from the same information: which areas above affect atoms a given area produced, or span a position where it removed some. Floating classification areas are left out of it.
- **Computability** is per span: a span of an unapplied layer's area is computable when free. Previews replay independently span by span, so computing only what is in view gives the same result as computing everything; do that if whole-document projection is slow.
- **Branches** form a persistent tree: a branch is its parent, a fork point, the change made there and its own layers above. Replaying a layer resolves its areas' anchors against the new text; an area conflicts when an atom it needs is missing or its input no longer matches what it recorded.
- **Edit history** is kept per layer, also once a layer is stacked upon, unless that turns out to impose unacceptable constraints on the implementation; if so, raise it rather than dropping it quietly.
- **Persistence** is an append-only operation log (layer created, area added, state changed, fork, and so on), replayed on load, with snapshots only if replay gets slow. It also gives the causal ordering history and reverts rely on.
- **The idle hour** that starts a new layer needs a clock; inject it so tests control time.

### Kept possible in the model, with no interface yet

The model must not rule these out, though nothing in the proof of concept lets the author do them:

- moving a layer to another place in the stack, as a fork that inserts it lower and replays the rest;
- forks that change more than leaving a layer out: applying an existing layer from anywhere in the tree on top of a branch, and editing a layer's contents, which makes an edited copy and a fork with the copy in place of the original;
- switching between branches, which makes the switched-to branch's active layer the one edits go into;
- per-area overrides of a layer's effect, which keep their state whatever state the layer moves to;
- replay that stops inside a layer, edit by edit, using the kept edit history;
- filtering the view by a classification layer, both ways (only what it marks, or everything except it).

## Assumptions for questions left open

These were deferred until the proof of concept can be played with (working doc Q32 to Q35); build the simplest behaviour and revisit:

- Whether a classification layer floats is the author's choice when creating it (Q32).
- When a layer beneath a floating classification is unapplied or forked out, a floating area keeps whatever of its text remains, and is not shown when none remains (Q33).
- Text replacing a span that straddles a floating area's boundary falls inside the area; an area whose text is all deleted is removed (Q34).
- With a floating layer's markings hidden, an insertion at its boundary lands outside the area (Q35).

Q30 (choosing between versions of a span when applying a layer) only arises with applying layers, which has no interface yet.

## As built

Where the build settled details the notes above leave open, or drifted from them:

- A layer's areas are derived, not stored: a transformation layer holds the atoms it removed and the atoms it created, and its areas are the maximal runs of those in the text beneath it, where atoms outside that text separate nothing. Merging within a layer and grouping typed changes by position both fall out of this. Area numbers are positions in that order, used by reverts and the view.
- Every branch shares one total order of atoms. A replacement's output goes right after its input; a pure insertion goes after whatever lower layers removed at that point. Replayed layers reuse the same atoms, so re-anchoring is checking for overlap with what was left out.
- A replacement counts as a removal of its input plus an insertion of its output, each overlapped on its own terms. So unapplying a replacement whose output a later layer overwrote shows its input next to the hidden span, and reverting it restores its input next to the later layer's text (see the open question raised with this build).
- Forking leaves out every unapplied layer. Layers below the lowest of them are shared with the old branch; the new branch's active layer is always a copy, so editing it never changes the old branch. Edit histories of copied layers are copied with them.
- An edit beneath a floating classification records how it moved that layer's bounds, so undo puts them back.
- Each edit is also an entry in its layer's history, with the atoms it removed, deleted and created; undo and redo replay those backwards and forwards.
- Live operations (typing, reverting) decide whether to start a new layer and log it as its own operation, so replaying the log never applies the idle-hour rule again.
- Hidden spans are global ranges of atoms grown to cover every applied area above that touches them; their size is the number of characters they hold with every layer applied.
- Front end formatting uses oxfmt, alongside oxlint. The bindings watcher uses watchexec, which must be installed separately.
- tsify's ABI attributes are deprecated (they leak on conversion errors), so the bindings use its `Ts<T>` wrapper and convert inside each function.

## Steps

### Tooling

- [x] `crates/core` and `crates/wasm` crates in the workspace
- [x] `web/` with Vite, Solid, CodeMirror 6, TypeScript (TypeScript 7 compiler for type-checking where possible), oxlint
- [x] `just` recipes: bindings build with the `wasm-bindgen` version check, watch, dev server, front end lint and type-check; `just check` covers them
- [x] CI: front end lint, type-check and build, and the WebAssembly build; Dependabot for npm

### Core

- [x] Atom sequence with stable ids and tombstones, and anchors on it
- [x] Layers and areas, both kinds, with merging within a layer (spec: LYR)
- [x] Stack, projection with layer states, markings output (spec: STK, LST)
- [x] Active layer, fixed and floating classification layers (spec: STK)
- [x] Overlap, including zero-width rules, and per-span computability (spec: STK)
- [x] Typing into the active layer, grouping by position, new-layer triggers including the idle hour (spec: EDT)
- [x] Declared areas (spec: EDT)
- [x] Edit history with undo and redo on the active layer (spec: EDT)
- [x] Reverts, whole and partial, with revert references (spec: REV)
- [x] Forks: leave a layer out, replay, stop at the first layer that can't be wholly replayed, provenance (spec: BRN)
- [x] Previews: projection with unapplied layers, uncomputable spans and the size of what they hide (spec: LST)
- [x] Operation log: serialise, replay, exact round trip (spec: DOC)
- [x] Plain text export (spec: DOC)
- [x] Property tests over random edit, toggle, revert and fork sequences

### Bindings

- [x] Boundary API: apply change, declare area, new layer, set state, revert, fork, leave preview, undo, redo, export, load and append log
- [x] Boundary types with tsify

### Front end

- [x] CodeMirror mounted once, driven by the core's projection, edits sent to the core, read-only during previews
- [x] Decorations for markings per layer, zero-width marker widgets, hover and selection details
- [x] Indicators for hidden uncomputable spans, with an estimate of how much is hidden
- [x] Cursor side at floating boundaries
- [x] Layer panel in Solid: layers in stack order, state controls, new layer (kind, fixed or floating, optional name)
- [x] Declare area from a selection; revert from an area; fork from a preview; leave a preview
- [x] Undo and redo bound to the active layer
- [x] IndexedDB persistence of the operation log, replayed on load
- [x] Export as plain text
