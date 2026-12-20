---
status: draft
---

# Layered editor proof of concept

The smallest editor that demonstrates the core idea from the design notes: a document whose visible text is the composition of named, overlapping, non-destructive range layers, where the author's own edits are layers too.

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
- There is no "base text" outside the layers: the document starts empty, and everything in it was put there by some layer (normally an edit session). This is what makes history and reversion fall out of the same model rather than being a separate feature.

### Layers and areas

- A layer has a name, a kind, and any number of areas.
- An area is a bounded range of the document: a start and an end, which may be equal (zero-width).
- Two kinds of area:
  - **Transformation:** holds an input and an output. Removal is a transformation with an empty output; insertion is one with an empty input; replacement has both.
  - **Classification:** marks a range without changing it (its output equals its input).
- Areas within one layer need not be contiguous or cover the document. Areas from different layers can overlap.
- Two kinds of layer, by where their areas come from:
  - **Manual layers:** the author creates a layer, selects a range, and adds an area to it, either a replacement (possibly empty, for a removal) or a classification. This stands in for what cleanup and classification models will later produce.
  - **Edit session layers:** every change the author types is recorded as transformation areas in the current edit session's layer (see below).
- Where a layer's areas come from makes no difference to how it composes: manual and edit session layers are the same thing in the stack.

### Composition

- Layers form an ordered stack. Each layer transforms the output of the layers below it, in their current states, and its areas are anchored in that text.
- "The input as seen by this layer" is therefore the projection of everything beneath it.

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

### Edit sessions

- There is always a current edit session; the author's typing goes into it.
- The author can start a new session at any point, optionally naming it. Otherwise sessions get a timestamp label.
- An edit session layer is an ordinary transformation layer: it can be put in any of the four states, so the author can see "what did I change this morning" in context, or preview the document without it.
- Adjacent keystrokes are grouped into one area, so a typed word or a deleted sentence is one area, not one per character.

### Reverting one area

- From any transformation area, the author can revert it: this makes a new area in the current edit session whose input is the area's current output and whose output is its original input.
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
- Editing pass types and presets, declared session purposes, input origin tracking. A session is just a session.
- Revision coverage as a feature: a coverage pass is representable as a manual classification layer, which is enough to show the mechanism fits.
- Staleness ("changed since reviewed"), annotations and notes, relationships between passages, scene/chapter identities and moving them.
- Prose-only filtering of commentary (hiding classified text from the view and export). See open questions.
- Formatting, export formats beyond plain text, project export with metadata, mobile polish.

## Open questions

- [x] **Composition order.** Decided: an ordered stack, with manual layers not special (see [Composition](#composition)).
- [ ] **Stack order.** Is a layer's position fixed when it is created (the top of the stack), or can the author move layers? Moving a layer below another changes the text its areas were anchored in, so this interacts with the next question.
- [ ] **Toggling a lower layer under an upper one.** If an upper area's input was produced by a lower area, and the lower area is unapplied, what does the upper area do? Options: it becomes dormant and says so; it applies to whatever now occupies its anchors; it forces the lower one on. Whatever we choose must never silently reintroduce or drop text.
- [ ] **Editing through a partly unapplied view.** If the author types while some layer is unapplied (looking at the original "um"), and edits inside text that only exists in that view, where does the edit land and what happens when the layer is reapplied? Simplest answer for the proof of concept: editing is only allowed while every layer is in an applied state (2 or 3) or overridden consistently, and the other states are read-only inspection. Is that acceptable, or is editing in any view part of the idea?
- [ ] **Overrides when a layer's state changes.** If an area is overridden to applied and the author then turns the whole layer on and off, does the override persist, or reset?
- [ ] **Session boundaries.** Explicit "new session" only, or also an idle timeout? Proposed: explicit only, plus a new session on each page load.
- [ ] **Keystroke grouping.** How do we group typing into areas: merge while contiguous, break on cursor jump, break on pause? What happens when the author edits inside an area of the current session: extend that area, or a new area on top?
- [ ] **Reverting when later edits overlap.** If text produced by an area has since been changed by another area, the inverse is no longer a clean swap. For the proof of concept, do we refuse and show both texts, or attempt it?
- [ ] **Prose-only filtering.** Is hiding a classification layer's text (not just its markings) needed to prove the idea, or can it wait? It is the one classification behaviour that changes what the view shows.
- [ ] **Platform shape.** Rust core compiled to WebAssembly behind a browser editor, a Rust server with a web front end, or a front-end-only first pass? This repo is a Rust workspace, which suggests the first.
- [ ] **Editor component.** Write our own rendering over a plain text model, or adapt an existing editor (ProseMirror, CodeMirror, Lexical) whose decoration and transaction model may or may not fit layers with zero-width markers.

## Implementation options

Working notes only; nothing decided.

### Anchoring

Areas must survive edits elsewhere without stale offsets, and deleted text must stay addressable for history and revert.

- **Stable atom ids.** Every inserted character (or run) gets a permanent id; deletion leaves a tombstone. Area bounds reference atom ids, so they survive insertion, deletion, and toggling. This is the RGA/sequence-CRDT shape without needing the distributed part yet, and it would extend naturally to the multi-device case later.
- **Offset rebasing.** Store offsets and rebase every area through each operation. Simpler to start, but every operation touches every area, and zero-width and deleted ranges are awkward.

Atom ids look like the better fit, since the "no base text, everything is a layer" choice already means every character has an originating area.

### Projection

The visible text is a function of the layers and their states, computed by walking the stack. Markings are a second output of the same walk (ranges in the projected text, plus zero-width positions for empty outputs). Export uses the same walk with markings discarded.

### Persistence

A local append-only log of operations (layer created, area added, state changed, session started), replayed on load, with occasional snapshots if replay gets slow. This also gives causal ordering for free, which the history and revert design depends on.

## Testing notes

- The design notes' example: "I, um, think so" with a filler layer marking "um" (and its comma) shows correctly in all four states, including the zero-width marker in state 2.
- A per-area override keeps one filler while the rest of its layer is applied, and survives a reload.
- Two overlapping manual layers (a removal inside a replacement, and the reverse) give the same result each time they are toggled in any order, and never duplicate or lose text.
- Typing before, inside and after an area keeps the area on the right text.
- An edit session in state 0 shows the document as it was before that session; in state 2 it marks every change made in it.
- Reverting a replacement restores the original wording as a new area in the current session, with the original area still in history.
- Reverting a revert restores the replacement.
- Export with every combination of markings on and off is byte-identical; export follows effect states and overrides.
- Reloading the page restores the document, layers, states and overrides exactly.
