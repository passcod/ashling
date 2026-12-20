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
- Typed with a keyboard in a browser.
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
- The top of the stack is the active layer, and it is the only layer that can be added to: anything below has layers anchored in its output.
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

- Every layer and every area can always be toggled. What varies is the result: it is wholly computable when everything the toggle changes is free, and partly computable when some of it is overlapped.
- An area that is free in some spans and overlapped in others toggles in all of them; its result is computable in the free spans and not in the overlapped ones. The area itself stays whole in its layer.
- Where the result is computable, the text above carries up identically. Where it isn't, that span stops at the last layer that replayed cleanly there, and shows the conflict.
- **For viewing**, a toggle shows its result, wholly or partly computed, as a read-only [preview](#previewing-down-the-stack).
- The document can only be edited when it is wholly computable. A partly computable result is only ever a read-only preview.
- **For editing**, when the result is wholly computable, turning a layer off makes a new branch without it, with every layer above replayed: a [fork](#forks) that leaves the layer out. The new branch becomes active and the author carries on writing in it.
- When the result is only partly computable, there is nothing to edit. The way to edit without the layer is a [fork](#forks) that also leaves out whatever can't be replayed, which gives a wholly computable branch.
- There is no turning it back on in that branch: the layer doesn't exist there. The original branch still has it, and switching back to it is how the author gets it back.
- Markings can always be toggled, since they never change the text.

### Previewing down the stack

Viewing a layer off isn't held up by some unrelated passage whose result can't be computed without it.

- Turning a layer off for viewing creates a temporary fork in the background: the stack without that layer, with everything above replayed onto it.
- Unlike a real fork, replay doesn't stop at the first conflict. It works at the granularity of [dependencies](#dependencies-between-layers), down to the character: wherever the turned-off layer's areas are free, the text is carried up identically and shown fully replayed. Where they are overlapped, that span stops at the last layer that replayed cleanly there, and is marked as such.
- So the author can inspect an edit several layers down even though some other passage depends on the layer in a way that can't be untangled.
- An overlapped span shows with its text faded away, showing the conflict instead, wherever it is; scrolling to one is when the author meets it.
- Leaving the preview discards the temporary fork; nothing about the active branch has changed.

### Forks

Exploratory, from discussion: the way through when a layer can't be turned off in place.

- A fork takes the stack at a point, changes it there (most simply: leaves a layer out), then replays the layers above in order, re-anchoring their areas in the new text, until a layer has an area that conflicts.
- The original stack is left intact; the fork becomes a branch of it. Forking repeatedly gives a tree of stacks, which is an undo/redo tree for the layers themselves.
- One branch is active at a time: it is what the editor shows, where edits go, and what is exported. The author can switch between branches.
- Replayed layers are new layers that record which layer they were replayed from, so provenance survives the fork.
- Forks are a different thing from reverting. A revert is a new edit at the top of the same branch, keeping history linear; a fork is an alternative history. Where a revert can't apply cleanly because later edits overlap, forking below the reverted area is the heavier alternative.
- Turning a layer off for editing is a fork that leaves the layer out, where nothing conflicts and the fork has every layer above. Where something conflicts, the fork leaves that out too, keeping what replays cleanly, so that the branch is wholly computable and can be edited.

### Effect and markings

- A transformation layer has two independent controls, giving the four states from the design notes:

  | state | effect | markings | shows |
  | --- | --- | --- | --- |
  | 0 | off | off | the input, unmarked |
  | 1 | off | on | the input, with affected ranges marked |
  | 2 | on | on | the output, with affected ranges marked; an empty output shows a zero-width marker |
  | 3 | on | off | the output, unmarked |

- Each area can override its layer's effect (applied while the layer is unapplied, or the reverse), so an author can keep one intentional "um" while the rest of the layer is applied.
- A classification layer has only the markings control, since its effect is the identity.
- The marking for each layer is distinguishable from the others (colour per layer is enough for now), and hovering or selecting a marked range says which layer and area it belongs to, and for a transformation, what the other side is.

### Editing

- Typing goes into the active layer when it is a transformation layer. When it is a classification layer, typing starts a new transformation layer on top of it, which becomes the active layer. The same holds later when the layer below is one a classifier model made.
- The author can start a new layer at any point, optionally naming it. Otherwise layers started by typing get a timestamp label.
- A layer of typed edits is an ordinary transformation layer: it can be put in any of the four states, so the author can see "what did I change this morning" in context, or preview the document without it.
- Any transformation layer can be edited further, whoever or whatever made it, as long as it is the top of the stack. A layer further down is reopened by [forking](#forks) so that it is the top of the branch, editing it there, and replaying the layers above it.
- Grouping typing into areas follows from areas in a layer never touching: an edit that touches or falls inside an area of the active layer extends that area, and an edit with at least one untouched character between it and any other area is a new one. Timing and cursor movement don't matter, only position.
- For example, starting from "Mary had a little lamb", with brackets showing the areas of the active layer:
  - "Ma[dd]y had a little lamb": one area, input "r", output "dd".
  - "Ma[deleine] had a [small] lamb": the first area grows to input "ry", output "deleine", not two areas "Ma[d][eleine]"; "small" is a new area, since untouched text separates it.
  - "Ma[deleine] had a [small] [sheep]": "sheep" is a third area, because the space between it and "small" was never edited. Had the author erased and retyped that space, it would be one area, "[small sheep]", with input "little lamb".

### Edit history within a layer

- A layer's areas are the net result of the edits that made it. Within the active layer, the individual edits are kept as a history, so the author has ordinary undo and redo while working, without that history being made of areas.
- Undo and redo act on the active layer only. Undoing everything in it leaves it empty; changing anything beneath it is a matter for reverting, toggling or forking, not undo.
- Once another layer is stacked on top, the history could be discarded, leaving only the areas, or kept. Keeping it might matter for replay: an area that conflicts as a whole might replay partly when taken edit by edit.

### Reverting one area

- From any transformation area, the author can revert it: this makes a new area in the active layer (starting a new transformation layer if the active one is a classification layer) whose input is the area's current output and whose output is its original input.
- The original area is unchanged and still shows in history; the revert area records which area it reverts.
- Reverting is distinct from toggling a layer's effect: toggling is a view, reverting is an edit.

### Export

- Export the document as plain text, using each layer's effect state (and per-area overrides), ignoring markings.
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
- Prose-only filtering of commentary (hiding classified text from the view and export). See open questions.
- Formatting, export formats beyond plain text, project export with metadata, mobile polish.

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
- [ ] **Q9. Showing a conflict in a preview.** When a part of the document can't be replayed, what does the author see once the text has faded: the text as of the last layer that replayed cleanly, the areas that conflict and the layer each belongs to, or both? How does a stopped part sit next to its fully replayed neighbours without reading as a single passage?
- [x] **Q10. What a "part" is for preview replay.** Decided: no fixed unit; as much or as little as the overlaps give, down to the character.
- [x] **Q11. Viewport-scoped replay.** Decided: an implementation detail. Replay is independent span by span, so replaying only what is in view gives the same result as replaying everything (see [Projection](#projection)).
- [x] **Q12. Forks in the proof of concept.** Decided: turning a layer off for editing makes a branch, so branches, switching between them and some view of the tree are in. A document that isn't wholly computable can't be edited, ever (see [Toggling](#toggling)).
- [ ] **Q13. Replay granularity for real forks.** Previews replay down to the character. For a real fork, replay whole layers and stop at the first layer with a conflicting area (keeps every replayed layer complete and coherent), or replay area by area, carrying the clean ones and setting the conflicting ones aside (gets further, but splits layers)?
- [ ] **Q14. After a conflict.** Do the layers from the conflict upwards just stay on the original branch, or can the author resolve the conflicting area by hand and carry on replaying?
- [ ] **Q15. What a fork can change.** Leaving a layer out is the obvious one. Also an area left out, a layer moved, or a layer replaced by an edited copy?
- [ ] **Q16. Editing across branches.** Does switching branch mean typing goes into the top layer of the branch switched to? Presumably yes, since a layer's areas belong to one stack.
- [ ] **Q17. Showing the tree.** How does the author see the branches, tell them apart, name them and switch? Possibly as little as a list with the fork point and what was changed, for the proof of concept.
- [ ] **Q18. Overrides when a layer's state changes.** If an area is overridden to applied and the author then turns the whole layer on and off, does the override persist, or reset?
- [ ] **Q19. When typing starts a new layer.** Beyond typing over a classification layer: only when the author asks, or also after an idle timeout, or on each page load? Proposed: when the author asks, plus on each page load.
- [x] **Q20. Keystroke grouping.** Decided: purely by position; areas in a layer never touch, so an edit touching or inside an area of the active layer extends it (see [Editing](#editing)).
- [ ] **Q21. Reverting when later edits overlap.** If text produced by an area has since been changed by another area, the inverse is no longer a clean swap. For the proof of concept, do we refuse and show both texts, or attempt it? Forking below the area is an alternative if forks are in.
- [ ] **Q22. Prose-only filtering.** Is hiding a classification layer's text (not just its markings) needed to prove the idea, or can it wait? It is the one classification behaviour that changes what the view shows.
- [ ] **Q23. Platform shape.** Rust core compiled to WebAssembly behind a browser editor, a Rust server with a web front end, or a front-end-only first pass? This repo is a Rust workspace, which suggests the first.
- [ ] **Q24. Editor component.** Write our own rendering over a plain text model, or adapt an existing editor (ProseMirror, CodeMirror, Lexical) whose decoration and transaction model may or may not fit layers with zero-width markers.
- [x] **Q25. Merging in layers made by declaring areas.** Decided: the rule holds for every layer. A classification is unary, so two adjacent spans marked by the same layer are one span (see [Layers and areas](#layers-and-areas)).
- [ ] **Q26. Keeping a layer's edit history.** Once a layer is stacked upon, is its edit history discarded or kept? Kept, could replay use it to get further than area by area, and could the author browse it? Discarded, a layer is fully described by its areas, which is simpler to reason about.
- [x] **Q27. Which layer is active.** Decided: always the top of the stack, the only layer that can be added to (see [Composition](#composition)).
- [ ] **Q28. Forks that leave conflicts out.** Are forks that leave out what can't be replayed in the proof of concept, or a follow-up? Without them, a layer with something overlapping it can be previewed off but never edited off. How much they leave out depends on Q13 and Q14.

## Implementation options

Working notes only; nothing decided.

### Anchoring

Areas must survive edits elsewhere without stale offsets, and deleted text must stay addressable for history and revert.

- **Stable atom ids.** Every inserted character (or run) gets a permanent id; deletion leaves a tombstone. Area bounds reference atom ids, so they survive insertion, deletion, and toggling. This is the RGA/sequence-CRDT shape without needing the distributed part yet, and it would extend naturally to the multi-device case later.
- **Offset rebasing.** Store offsets and rebase every area through each operation. Simpler to start, but every operation touches every area, and zero-width and deleted ranges are awkward.

Atom ids look like the better fit, since the "no base text, everything is a layer" choice already means every character has an originating area.

### Branches

Branches share everything below their fork point, so the tree is naturally a persistent structure: each branch is a parent branch, a fork point, the change made there, and its own layers above. With atom ids, replaying a layer means resolving its areas' anchors against the new text: an area conflicts when an atom it needs isn't there, or its input no longer matches what it recorded. Dependencies for the turn-off check fall out of the same information, by asking which areas above reference atoms a given area produced or bordered.

### Projection

The visible text is a function of the layers and their states, computed by walking the stack. Markings are a second output of the same walk (ranges in the projected text, plus zero-width positions for empty outputs). Export uses the same walk with markings discarded.

Previews can replay only the part of the document in view, as it scrolls: since each span replays independently, the result is the same as replaying the whole document, just cheaper.

### Persistence

A local append-only log of operations (layer created, area added, state changed), replayed on load, with occasional snapshots if replay gets slow. This also gives causal ordering for free, which the history and revert design depends on.

## Testing notes

- The design notes' example: "I, um, think so" with a filler layer marking "um" (and its comma) shows correctly in all four states, including the zero-width marker in state 2.
- A per-area override keeps one filler while the rest of its layer is applied, and survives a reload.
- Two overlapping layers of declared areas (a removal inside a replacement, and the reverse) give the same result each time they are toggled in any order, and never duplicate or lose text.
- Typing before, inside and after an area keeps the area on the right text.
- A layer of typed edits in state 0 shows the document as it was before that layer; in state 2 it marks every change made in it.
- Reverting a replacement restores the original wording as a new area in the active layer, with the original area still in history.
- Reverting a revert restores the replacement.
- Export with every combination of markings on and off is byte-identical; export follows effect states and overrides.
- Reloading the page restores the document, layers, states and overrides exactly.
