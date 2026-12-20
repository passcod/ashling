---
status: draft
---

# Layered editor proof of concept

The smallest editor that demonstrates the core idea from the [design notes](../../../docs/design-notes.md): a document whose visible text is the composition of named, overlapping, non-destructive range layers, where the author's own edits are layers too.

## The idea being proven

Everything in the design notes that changes, classifies or annotates text (cleanup, commentary classification, revision coverage, the author's own editing sessions, reverts) is meant to share one mechanism: bounded areas grouped into layers, each area holding its original input and its result, toggled and inspected without losing anything.
If that mechanism holds up with a keyboard and hand-made layers, the AI and voice features later become producers of layers rather than things that rewrite the document.
If it doesn't hold up (composition is ambiguous, anchors drift, editing through a partly-unapplied view is incoherent), we want to find out before building anything on top of it.

So the proof of concept is the "no AI" mode of the eventual product, reduced to one document, one device and one author.

## Behaviour

### Document

- One document, plain text, paragraphs separated by line breaks. No formatting beyond paragraphs.
- Typed with a keyboard, in whichever front end the proof of concept has (Q23, Q24).
- The document persists locally across reloads with no explicit save.
- There is no "base text" outside the layers: the document starts empty, and everything in it was put there by some layer (normally a layer of typed edits). This is what makes history and reversion fall out of the same model rather than being a separate feature.

### Layers and areas

- A layer has a name, a kind (transformation or classification), and any number of areas of its kind.
- An area is a bounded range of the document: a start and an end, which may be equal (zero-width).
- Two kinds of area:
  - **Transformation:** holds an input and an output. Removal is a transformation with an empty output; insertion is one with an empty input; replacement has both.
  - **Classification:** marks a range without changing it (its output equals its input).
- A classification layer is unary: the layer is the class. "Author commentary" is a layer whose areas are the commentary; it is not a layer sorting text into narrative and commentary, and unmarked text carries no class of its own.
- Areas within one layer need not be contiguous or cover the document. Areas from different layers can overlap.
- Within one layer, two areas are never separated by zero characters: an area that would touch or overlap another area of the same layer merges with it into one area, whose input is the combined original text and whose output is the combined result.
- There are no kinds of layer by where their areas come from. In the proof of concept every layer is made by the author; later, cleanup and classification models will make layers too, and those are the same thing in the stack.
- The author adds areas to the active layer in two ways:
  - **Typing:** every change typed into the text is recorded as transformation areas (see [Editing](#editing)).
  - **Declaring an area:** selecting a range and adding a replacement (possibly empty, for a removal) or a classification. This is how the author makes, by hand, the kind of layer models will produce later.

### Composition

- Layers form an ordered stack. Each layer transforms the output of the layers below it, in their current states, and its areas are anchored in that text.
- "The input as seen by this layer" is therefore the projection of everything beneath it.
- The top of the stack is the active layer, and it is the only layer that can be added to: anything below has layers anchored in its output. [Floating classification layers](#floating-classification-layers) are the exception: they stay above, and the active layer is the top layer beneath them.
- New layers go on top, becoming the active layer. Moving a layer elsewhere in the stack isn't meaningful enough to build for the proof of concept, but nothing in the model should rule it out; it would likely be a [fork](#forks) in which the layer is inserted at a lower point and the rest replayed.

### Dependencies between layers

- A span of an area is **overlapped** where some area in a layer above it affects the same text, and **free** where no area above it does.
- Where none of the layers above a given layer has an area, text passes up through them unchanged, character for character.
- Toggling a free span has a result that can be computed from the top of the stack: nothing above was written against it, so the text above carries up unchanged.
- Toggling an overlapped span has no computable result without first taking away the intervening layers, because something above was written against what it did.
- Zero-width points follow from what an area affects. Where a lower area removed text, the zero-width point it leaves is overlapped only by an area above that spans across it; one that merely starts or ends there doesn't overlap it. An insertion's input is empty, so it affects no text below it and overlaps nothing there, wherever it lands.
- So an area depends on a lower area exactly where it overlaps it. The granularity is the character, not the area, paragraph or layer.

To picture it, lay each layer out as a strip running from the beginning of the document to the end, with its areas as segments where they fall, and the strips in stack order. A segment is overlapped wherever a strip above has a segment over the same stretch, and free otherwise. This illustration (of revision passes, but the shape is the same for any layers) is a picture of the concept, not of a feature:

![Illustrative layer strips: one row per layer, segments where each layer has areas, along the manuscript from beginning to end](layer-strips.jpg)

### Toggling

- Every layer can always be toggled. What varies is the result: it is wholly computable when everything the toggle changes is free, and partly computable when some of it is overlapped.
- When a layer toggles, an area of it that is free in some spans and overlapped in others toggles in all of them; its result is computable in the free spans and not in the overlapped ones. The area itself stays whole in its layer.
- Where the result is computable, the text above carries up identically. Where it isn't, that span has no text to show (see [Previewing down the stack](#previewing-down-the-stack)).
- **For viewing**, a toggle shows its result, wholly or partly computed, as a read-only [preview](#previewing-down-the-stack).
- The document can only be edited when it is wholly computable. A partly computable result is only ever a read-only preview.
- So with a layer toggled, the author has two options: go back to the top of the stack, or [fork](#forks) without the layer. The fork replays the layers above and stops where the document ceases to be computable, which leaves a branch that is wholly computable, and the author carries on writing in it. When the toggled result was wholly computable, replay reaches the top and the branch has every layer above.
- There is no turning it back on in that branch: the layer doesn't exist there. The original branch still has it in the model, but the proof of concept offers no way back to it: forking is one way.
- Markings can always be toggled, since they never change the text.

### Previewing down the stack

Viewing a layer off isn't held up by some unrelated passage whose result can't be computed without it.

- Turning a layer off for viewing creates a temporary fork in the background: the stack without that layer, with everything above replayed onto it.
- Unlike a real fork, replay doesn't stop at the first conflict. It works at the granularity of [dependencies](#dependencies-between-layers), down to the character: wherever the turned-off layer's areas are free, the text is carried up identically and shown fully replayed. Where they are overlapped, that span stops at the last layer that replayed cleanly there, and is marked as such.
- So the author can inspect an edit several layers down even though some other passage depends on the layer in a way that can't be untangled.
- For the proof of concept, an uncomputable span is hidden completely and replaced by an obvious indicator, perhaps with an estimate or visualisation of how much text is unavailable there. What else to show there (the text as of the last layer that replayed cleanly, the conflicting areas) is for later work.
- Leaving the preview discards the temporary fork; nothing about the active branch has changed.

### Forks

- A fork takes the stack at a point, changes it there (most simply: leaves a layer out), then replays the layers above in order, re-anchoring their areas in the new text, and stops where the document ceases to be computable: at the first layer that can't be wholly replayed, which is left out with everything above it. The branch it makes is therefore always wholly computable and editable.
- The original stack is left intact; the fork becomes a branch of it. Forking repeatedly gives a tree of stacks, which is an undo/redo tree for the layers themselves.
- One branch is active at a time: it is what the editor shows, where edits go, and what is exported. Switching to a branch would make its top layer the active layer, so typing goes there.
- The proof of concept has no view of the tree of branches and no switching between them: forking moves the author onto the new branch, and the branch they left stays in the model only. The one way back is cancelling a [preview](#previewing-down-the-stack), whose temporary fork is discarded, returning to the active branch at its tip.
- Replayed layers are new layers that record which layer they were replayed from, so provenance survives the fork.
- Forks are a different thing from reverting. A revert is a new edit at the top of the same branch, keeping history linear; a fork is an alternative history. Where a revert can't apply cleanly because later edits overlap, forking below the reverted area is the heavier alternative.
- There is one kind of fork. Turning a layer off for editing is a fork that leaves the layer out; how far its replay gets depends only on what overlaps the layer.

### Building on a branch

What a fork can change decomposes into two things. Beyond leaving a layer out and typing into the top layer, none of this can be done in the proof of concept: there is no interface for it. The model must not rule it out.

- **Stacking layers.** On top of a branch, the author can add new layers, and can also try to apply an existing layer taken from anywhere in the tree, in any order, as long as the document remains computable.
  - Applying an existing layer re-anchors its areas in the branch's text. Where spans don't apply cleanly, the author is shown which, and chooses for each which version to keep, or edits either to make it work.
  - The applied layer is a new layer that records which layer it was applied from, like a replayed one.
- **Editing a layer's contents.** A layer itself can be edited: areas or spans of them taken out, or changed. Editing a layer that isn't the top of the stack can't change it in place, since layers above are anchored in its output; it implicitly makes a new, edited copy of the layer and a fork with that copy in place of the original, and replays the layers above as any fork does.
- Leaving a layer out, the simplest fork, is then just the case where the edited copy is empty. Reopening a layer for further typing (see [Editing](#editing)) is the case where the copy is edited by typing.

### Effect and markings

- A transformation layer has two independent controls, giving the four states from the design notes. "Turning a layer off" is shorthand for moving it to state 0, unapplied and unmarked; "turning it on" is the reverse.

  | state | effect | markings | shows |
  | --- | --- | --- | --- |
  | 0 | off | off | the input, unmarked |
  | 1 | off | on | the input, with affected ranges marked |
  | 2 | on | on | the output, with affected ranges marked; an empty output shows a zero-width marker |
  | 3 | on | off | the output, unmarked |

- Areas follow their layer's state. Overriding one area's effect against its layer's, to keep one intentional "um" while the rest of the layer is applied, is out of the proof of concept. When it comes, an override keeps its state whatever state its layer moves to.
- A classification layer has only the markings control, since its effect is the identity.
- The marking for each layer is distinguishable from the others (colour per layer is enough for now), and hovering or selecting a marked range says which layer and area it belongs to, and for a transformation, what the other side is.

### Editing

- Typing goes into the active layer when it is a transformation layer. When it is a fixed classification layer, typing starts a new transformation layer on top of it, which becomes the active layer. The same holds later when the layer below is one a classifier model made.
- The author can start a new layer at any point, optionally naming it. Otherwise layers started by typing get a timestamp label.
- An idle hour also starts a new layer: the first thing typed an hour or more after the last edit to the active layer goes into a new transformation layer on top.
- Reloading the page has no effect on layers, so a reload is a harmless way to clear transient trouble without changing the author's experience.
- A layer of typed edits is an ordinary transformation layer: it can be put in any of the four states, so the author can see "what did I change this morning" in context, or preview the document without it.
- Any transformation layer can be edited further, whoever or whatever made it, as long as it is the top of the stack. A layer further down is reopened by [forking](#forks) so that it is the top of the branch, editing it there, and replaying the layers above it.
- Grouping typing into areas follows from areas in a layer never touching: an edit that touches or falls inside an area of the active layer extends that area, and an edit with at least one untouched character between it and any other area is a new one. Timing and cursor movement don't matter, only position.
- For example, starting from "Mary had a little lamb", with brackets showing the areas of the active layer:
  - "Ma[dd]y had a little lamb": one area, input "r", output "dd".
  - "Ma[deleine] had a [small] lamb": the first area grows to input "ry", output "deleine", not two areas "Ma[d][eleine]"; "small" is a new area, since untouched text separates it.
  - "Ma[deleine] had a [small] [sheep]": "sheep" is a third area, because the space between it and "small" was never edited. Had the author erased and retyped that space, it would be one area, "[small sheep]", with input "little lamb".

### Floating classification layers

Exploratory. A classification layer at a fixed position in the stack describes the text as it was when the layer was made; typing over it starts a new layer above it, and the classification says nothing about the new text. Some classifications, perhaps most, are better kept describing the current text as it is edited: commentary is still commentary after it has been corrected.

- A floating classification layer stays above every transformation layer as edits are made beneath it. The active layer is then the top transformation layer, under the floating layers, and typing goes there rather than starting a new layer.
- Since classification never changes text, floating above edits doesn't stop the document being computable: a floating area marks whatever text now lies between its bounds.
- The proof of concept builds both, fixed and floating classification layers, to see which works better, and for which kinds of classification.

### Cursor at an area boundary

- Where an area boundary is visible (its layer's markings are on), the author can place the cursor on either side of it, even when both sides are the same position in the text.
- For example, with "[Mary had a little lamb.]{ A classic reference.}", where the space before "A" ended up inside the floating classification area {}, inserting between the "." and the space can go inside the classification, so that the new text is marked, or outside it, so that it isn't.
- This matters wherever a boundary is one an insertion could land on either side of: floating classification areas, and areas of the active layer itself. An insertion at the boundary of an area in a fixed layer below the active one overlaps nothing there, so the side makes no difference to it.

### Edit history within a layer

- A layer's areas are the net result of the edits that made it. Within the active layer, the individual edits are kept as a history, so the author has ordinary undo and redo while working, without that history being made of areas.
- Undo and redo act on the active layer only. Undoing everything in it leaves it empty; changing anything beneath it is a matter for reverting, toggling or forking, not undo.
- The history is kept once another layer is stacked on top, not discarded, unless keeping it imposes unacceptable constraints on the implementation. It may matter later for replay: an area that conflicts as a whole might replay partly when taken edit by edit.

### Reverting one area

- From any transformation area, the author can revert it: this makes a new area in the active layer (starting a new transformation layer if the active one is a classification layer) whose input is the area's current output and whose output is its original input.
- Reverting is an edit, so it is only possible where editing is: on the active branch at its top, with the document wholly computable.
- For an area further down the stack, what is reverted depends on what overlaps it:
  - where the area is wholly free, the whole area is reverted;
  - where it is partly overlapped, only its free spans are reverted, the parts of it still visible at the top. The overlapped spans, and whatever was written over them, are left as they are.
- The original area is unchanged and still shows in history; the revert area records which area it reverts.
- Reverting is distinct from toggling a layer's effect: toggling is a view, reverting is an edit.

### Export

- Export the document as plain text, using each layer's effect state, ignoring markings.
- Toggling markings never changes what is exported.

## Cut from the proof of concept

Kept out to keep the core idea isolated. Each could be added later as a producer or consumer of layers.

- Voice: recording, transcription, provisional/confirmed text, dictation insertion point.
- AI of any kind: cleanup, classification, vocabulary, semantic search, and therefore the AI participation modes.
- Cross-device live sessions, sync, offline reconciliation, a backend.
- Accounts, authentication, multiple users, multiple documents or projects.
- Editing pass types and presets, declared purposes, input origin tracking. A layer is just a layer.
- Revision coverage as a feature: a coverage pass is representable as a classification layer, which is enough to show the mechanism fits.
- Staleness ("changed since reviewed"), annotations and notes, relationships between passages, scene/chapter identities and moving them.
- Filtering by classification layer: showing only the text a classification layer marks, or everything except it. For commentary that is both a prose-only and a commentary-only view, but it applies to any classification layer. In a narrative with several points of view, a layer per character would give "only character A's parts" or "everything except character A's parts", which helps check continuity: does every character know this, or only A, and if only A, does anyone act on information they don't have?
- Applying existing layers from elsewhere in the tree, and editing a layer's contents directly (see [Building on a branch](#building-on-a-branch)): possible in the model, with no interface for them.
- Per-area overrides of a layer's effect.
- Formatting. The product will want it eventually, possibly as a markup language such as Markdown or Typst underneath, which would keep the document text and layers working over it unchanged. The proof of concept is plain text only, and the choice of editor component (Q24) shouldn't rule formatting out.
- Export formats beyond plain text, project export with metadata, mobile polish.

## Open questions

Numbered for reference. Numbers are permanent: new questions get the next number, and decided ones keep theirs.

- [x] **Q1. Composition order.** Decided: an ordered stack, with no layer special because of where its areas came from (see [Composition](#composition)).
- [x] **Q2. Stack order.** Decided: new layers go on top; moving layers is not built, but kept possible in the model.
- [x] **Q3. Toggling a lower layer under an upper one.** Decided: always possible; the result is computable where the layer's areas are free and not where they are overlapped (see [Toggling](#toggling)).
- [x] **Q4. What counts as a dependency.** Decided: overlap, at character granularity (see [Dependencies between layers](#dependencies-between-layers)). Bordering doesn't count; overlapping does.
- [x] **Q5. Overlap at zero-width points.** Decided: a removal's zero-width point is overlapped only by an area spanning across it, and an insertion overlaps nothing below it (see [Dependencies between layers](#dependencies-between-layers)).
- [x] **Q6. Partly overlapped areas.** Decided: the area toggles, and its result is computable in its free spans and not in its overlapped ones; the area stays whole in its layer (see [Toggling](#toggling)).
- [x] **Q7. Editing through a partly unapplied view.** Decided: viewing a layer off is a read-only [preview](#previewing-down-the-stack); editing with it off is a fork that leaves it out (see [Toggling](#toggling)).
- [x] **Q8. Turning a layer back on after editing.** Decided: no, since turning it off for editing made a branch in which the layer doesn't exist. The original branch keeps it.
- [x] **Q9. Showing a conflict in a preview.** Decided for the proof of concept: the uncomputable span is hidden completely behind an obvious indicator, perhaps with an estimate or visualisation of how much is unavailable. Anything richer is for later work.
- [x] **Q10. What a "part" is for preview replay.** Decided: no fixed unit; as much or as little as the overlaps give, down to the character.
- [x] **Q11. Viewport-scoped replay.** Decided: an implementation detail. Replay is independent span by span, so replaying only what is in view gives the same result as replaying everything (see [Projection](#projection)).
- [x] **Q12. Forks in the proof of concept.** Decided: turning a layer off for editing makes a branch, so branches are in; switching between them and a view of the tree are not (Q17, Q31). A document that isn't wholly computable can't be edited, ever (see [Toggling](#toggling)).
- [x] **Q13. Replay granularity for real forks.** Decided for the proof of concept: a fork's replay always stops at a layer boundary. The first layer that can't be wholly replayed is left out, with everything above it. Stopping inside a layer, edit by edit, may come later (see Q26).
- [x] **Q14. After a conflict.** Decided: replay stops there, and what wasn't replayed stays only on the original branch. There is no resolving by hand and carrying on.
- [x] **Q15. What a fork can change.** Decided: anything, decomposed into stacking layers (new ones, or existing ones from anywhere in the tree, as long as the document computes) and editing a layer's contents, which implicitly makes an edited copy and a fork (see [Building on a branch](#building-on-a-branch)).
- [x] **Q16. Editing across branches.** Decided: switching branch makes the top layer of the branch switched to the active layer.
- [x] **Q17. Showing the tree.** Decided: nothing in the proof of concept.
- [x] **Q18. Overrides when a layer's state changes.** Decided: an override would keep its state, but per-area overrides are out of the proof of concept.
- [x] **Q19. When typing starts a new layer.** Decided: over a classification layer, when the author asks, and after an hour without edits; a page load has no effect (see [Editing](#editing)).
- [x] **Q20. Keystroke grouping.** Decided: purely by position; areas in a layer never touch, so an edit touching or inside an area of the active layer extends it (see [Editing](#editing)).
- [x] **Q21. Reverting when later edits overlap.** Decided: reverting happens only at the top of the active branch, and reverts an area's free spans: the whole area when it is wholly free, only the visible part when it is partly overlapped (see [Reverting one area](#reverting-one-area)).
- [x] **Q22. Prose-only filtering.** Decided: later work, generalised to filtering by any classification layer, both ways (see [Cut from the proof of concept](#cut-from-the-proof-of-concept)).
- [x] **Q23. Platform shape.** Decided: the model in a core Rust crate, independent of any front end; the proof of concept's front end is a web one over the core compiled to WebAssembly (see [Core and front ends](#core-and-front-ends)).
- [x] **Q24. Editor component.** Decided: CodeMirror 6. Its plain text model matches the document, with marks and widgets for markings and zero-width markers, and it suits a markup language underneath when formatting comes.
- [x] **Q25. Merging in layers made by declaring areas.** Decided: the rule holds for every layer. A classification is unary, so two adjacent spans marked by the same layer are one span (see [Layers and areas](#layers-and-areas)).
- [x] **Q26. Keeping a layer's edit history.** Decided: keep it for now, unless it imposes unacceptable constraints at implementation time.
- [x] **Q27. Which layer is active.** Decided: always the top of the stack, the only layer that can be added to (see [Composition](#composition)).
- [x] **Q28. Forks that leave conflicts out.** Decided: not a separate thing. Every fork's replay stops where the document ceases to be computable, and forks are in (Q12).
- [x] **Q29. Building on a branch in the proof of concept.** Decided: possible in the model, or at least not ruled out by it, but with no interface to do it.
- [ ] **Q30. Choosing between versions of a span.** For later, since Q29 leaves it out of the proof of concept. When an applied layer's span doesn't apply cleanly and the author picks the branch's version, is that span dropped from the applied layer (its copy is edited), or kept and marked as not applied? The first keeps the rule that a branch is wholly computable without exceptions; the second keeps more of what the layer was.
- [x] **Q31. Getting back to another branch.** Decided: you don't, in the proof of concept; forking is one way. The exception is a preview's temporary fork: cancelling it goes back to the active branch at its tip.
- [ ] **Q32. Which classification layers float.** Deferred until the proof of concept is built and can be played with; the build picks the simplest behaviour to try. All of them, the author's choice per layer, or decided by what kind of classification it is? Building both in the proof of concept is meant to inform this.
- [ ] **Q33. Floating layers and toggling.** Deferred until the proof of concept is built and can be played with; the build picks the simplest behaviour to try. When a layer beneath a floating classification is toggled or forked out, a floating area's bounds may fall in text that is no longer there. Does it shrink to what remains, disappear when nothing remains, and does any of this count against the document being computable?
- [ ] **Q34. Edits across a floating boundary.** Deferred until the proof of concept is built and can be played with; the build picks the simplest behaviour to try. When an edit replaces text that straddles a floating area's boundary, does the new text fall inside the area, outside it, or split at some point? Likewise deleting all of an area's text: does the area remain as a zero-width point, or go?
- [ ] **Q35. Cursor side when the boundary isn't visible.** Deferred until the proof of concept is built and can be played with; the build picks the simplest behaviour to try. With the layer's markings off, the author can't choose a side. Which side does an insertion land on: inside, outside, or whichever side the cursor came from?
- [x] **Q36. Front end tooling.** Decided: TypeScript (with the TypeScript 7 compiler wherever possible), Vite, npm, oxlint.
- [x] **Q37. UI outside the editor.** Decided: Solid (see [UI framework](#ui-framework-q37)).
- [x] **Q38. Building the bindings.** Decided: cargo and the generator directly from `just`, generating plain browser modules, with a watcher for development (see [Building the bindings](#building-the-bindings-q38)).
- [x] **Q39. Types across the boundary.** Decided: generated wherever possible for the interface (see [Generating types](#generating-types-q39)).
- [ ] **Q40. Type generation crate.** Candidates checked in [Generating types](#generating-types-q39). Leaning tsify, the only one that also types the exported functions' signatures, and maintained again since 2025.

## Implementation options

Working notes only; nothing decided except where marked.

### Core and front ends

Decided (Q23, Q24): the layer model, composition, dependencies, replay, forks and history live in a core Rust crate with no front end in it. Front ends are separate, and could later be a native GUI in Rust or something else. The proof of concept's front end is a web one, built on CodeMirror 6, over the core compiled to WebAssembly.

### Repository layout

Proposed:

- `crates/core`: the model, pure Rust, no WebAssembly or browser dependencies. Where nearly all the testing happens, including property tests for the composition, overlap and replay invariants.
- `crates/wasm`: thin bindings exposing the core to JavaScript. No logic of its own beyond converting at the boundary.
- `web/`: the front end, TypeScript, built with Vite, importing the bindings as a package built from `crates/wasm`. CodeMirror for the text; a UI framework or plain DOM for the rest (Q37).
- Front end tooling (Q36): TypeScript, type-checked with the native TypeScript 7 compiler wherever it can be; Vite; npm; oxlint.
- `just` recipes to build the bindings and run the dev server; CI and Dependabot extended to cover the front end and the WebAssembly build.

### The editor boundary

The core is the source of truth; CodeMirror is a view of the core's projection.

- CodeMirror reports each change as replaced ranges in the projected text. The front end hands those to the core, which records them in the active layer (or refuses them, when the document isn't editable) and returns the new projection and markings.
- Markings become CodeMirror decorations: marks over ranges, and widgets for zero-width markers. Which side of a boundary the cursor is on maps onto CodeMirror's notion of which side a position or widget associates with.
- To keep typing smooth, the front end can let CodeMirror apply a typed change optimistically and reconcile with the core's answer, which for ordinary typing is the same text.
- Positions cross the boundary as offsets in the projected text; the core maps them to atoms. Atom ids never leave the core.

### UI framework (Q37)

The editor itself is CodeMirror whatever we pick: it manages its own DOM and is mounted once, with the framework never re-rendering inside it. The framework only covers the layer list, layer states, new-layer and preview controls. Those update when the core answers an edit, which is not often in rendering terms, so speed hardly separates the options.

- **React.** The most familiar and the largest ecosystem; any problem has been solved before. The core fits naturally as an external store it subscribes to. Heaviest of the options, and its re-rendering model is the least precise, neither of which matters at this size.
- **Preact.** The React API at a fraction of the size, with signals for fine-grained updates. Smaller ecosystem; React libraries mostly work through a compatibility layer, with occasional friction.
- **Solid.** Fine-grained reactivity without a virtual DOM, JSX syntax, small and fast. Smaller ecosystem and fewer people know it. Its JSX needs its own compile step, which Vite handles with a plugin.
- **Svelte.** Small, pleasant, compiled. But components live in their own file format, which the TypeScript 7 compiler and oxlint don't fully understand: type-checking needs Svelte's own checker on the older compiler, and linting only covers part of each file. That cuts against Q36.
- **Plain DOM.** No dependency at all. Fine for a list of layers with a few buttons each; becomes the problem once the controls grow state of their own.

The JSX options (React, Preact, Solid) are plain TypeScript files, so they work with the TypeScript 7 compiler and oxlint as they are.

Decided: Solid.

### Building the bindings (Q38)

Rust becomes a JavaScript package in two steps: compile to WebAssembly, then generate the JavaScript glue and type declarations with the bindings generator, whose version must match the bindings crate exactly. Optionally a third: shrink the output with an optimiser.

- **A packaging tool that wraps the steps.** One command; it fetches the matching generator itself and writes a ready-made npm package. But it is another tool between us and the build, whose maintenance has been uncertain since the WebAssembly working group that kept it was wound down, and it does less than its packaging suggests.
- **Cargo and the generator directly, from a `just` recipe.** Every step visible, nothing extra installed beyond the generator, pinned to the version in the lockfile (the recipe can read it from there and refuse a mismatch). The most moving parts written down, the fewest running.
- **A Vite plugin that runs the build.** Rebuilds the bindings when the Rust changes during development, all from the dev server. Adds a plugin, typically a thin and lightly maintained one, on top of one of the above.

Separately, the generated module can be in the form for bundlers, which Vite then needs a plugin to load, or the form for plain browser modules, which exposes an explicit initialisation call and loads in Vite as is.

Decided: the direct route, generating for plain browser modules, with a file watcher rebuilding the bindings while the Vite dev server reloads the front end. No plugins, nothing hidden.

### Generating types (Q39)

Generated wherever the interface allows. The bindings generator already writes TypeScript declarations for exported functions and classes. For the data crossing the boundary (projection, markings, layer list, operations), the types are plain serialisable Rust types; a crate that derives TypeScript declarations from them alongside their serialisation keeps both sides in step (Q40).

Candidates, as checked in December 2026 (crates.io and the repositories' commit history):

- **tsify** (0.5.8, August 2026; commits through mid-December 2026). Derives declarations next to serde's derives and emits them into the bindings generator's own `.d.ts`, with a wrapper type so exported functions take and return these types directly and their signatures are typed. It went quiet from 2023 to 2025, which is why a fork existed; it has been actively maintained again since April 2025, keeping in step with new bindings generator releases.
- **tsify-next**: that fork. Now deprecated in favour of tsify, which absorbed its features; no commits since April 2025. Not a candidate.
- **ts-rs** (12.0.1, January 2026; commits through December 2026; the most downloaded). Mature and stable. Writes standalone `.ts` files, by default when the tests run, or programmatically. Knows nothing of the bindings generator: exported functions would take untyped values unless each signature is annotated by hand, which partly defeats generating.
- **specta** (2.0 still a release candidate, rc.29 in December 2026, after a long run of release candidates; very active). A general type exporter to many languages, built mainly for Tauri and its RPC layer. Its TypeScript exporter is at 0.0.x. Powerful, but the least settled, and like ts-rs not tied into the bindings generator.
- **typeshare** (1.0.5, January 2026): generates several languages from annotated types through its own command-line tool, aimed at sharing types across a whole application rather than a WebAssembly boundary. Another tool in the build for no gain here.

Leaning tsify: the only one that types the functions at the boundary as well as the data, which is what "generated wherever possible for the interface" asks for, and it is maintained again.

### Persistence location

The core produces and consumes the operation log but does no storage itself, so it stays usable anywhere. The front end stores the log in the browser's IndexedDB, appending as operations happen, which is what makes a reload harmless.

### Anchoring

Areas must survive edits elsewhere without stale offsets, and deleted text must stay addressable for history and revert.

- **Stable atom ids.** Every inserted character (or run) gets a permanent id; deletion leaves a tombstone. Area bounds reference atom ids, so they survive insertion, deletion, and toggling. This is the RGA/sequence-CRDT shape without needing the distributed part yet, and it would extend naturally to the multi-device case later.
- **Offset rebasing.** Store offsets and rebase every area through each operation. Simpler to start, but every operation touches every area, and zero-width and deleted ranges are awkward.

Atom ids look like the better fit, since the "no base text, everything is a layer" choice already means every character has an originating area.

### Branches

Branches share everything below their fork point, so the tree is naturally a persistent structure: each branch is a parent branch, a fork point, the change made there, and its own layers above. With atom ids, replaying a layer means resolving its areas' anchors against the new text: an area conflicts when an atom it needs isn't there, or its input no longer matches what it recorded. Overlaps fall out of the same information, by asking which areas above affect atoms a given area produced, or span the point where it removed some.

### Projection

The visible text is a function of the layers and their states, computed by walking the stack. Markings are a second output of the same walk (ranges in the projected text, plus zero-width positions for empty outputs). Export uses the same walk with markings discarded.

Previews can replay only the part of the document in view, as it scrolls: since each span replays independently, the result is the same as replaying the whole document, just cheaper.

### Persistence

A local append-only log of operations (layer created, area added, state changed), replayed on load, with occasional snapshots if replay gets slow. This also gives causal ordering for free, which the history and revert design depends on.

## Testing notes

- The design notes' example: "I, um, think so" with a filler layer marking "um" (and its comma) shows correctly in all four states, including the zero-width marker in state 2.
- Two overlapping layers of declared areas (a removal inside a replacement, and the reverse) give the same result each time they are toggled in any order, and never duplicate or lose text.
- Typing before, inside and after an area keeps the area on the right text.
- A layer of typed edits in state 0 shows the document as it was before that layer; in state 2 it marks every change made in it.
- Reverting a replacement restores the original wording as a new area in the active layer, with the original area still in history.
- Reverting a revert restores the replacement.
- Reverting an area that a later layer partly overlaps reverts only its free spans, and leaves the later layer's text untouched.
- Export with every combination of markings on and off is byte-identical; export follows effect states.
- Reloading the page restores the document, layers and states exactly.
