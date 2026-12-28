# Layered editor proof of concept: test cases

Automated scenarios, almost all at the level of the core crate, where the model can be driven directly and the projection read back as text.
Scenarios a person has to run are manual test cases, not listed here.

## Layers and areas

- [x] Declare a replacement, a removal and an insertion; each keeps its input and output through every state of its layer (verifies spec: LYR#transformation-areas)
- [x] Declare two areas in one layer that touch; they merge into one area whose input and output are the combined text (verifies spec: LYR#merging-within-a-layer)
- [x] Declare two classification areas in one layer that touch; they merge into one area covering both ranges (verifies spec: LYR#merging-within-a-layer)
- [x] Areas of two different layers over the same text stay separate (verifies spec: LYR#merging-within-a-layer)
- [x] Typing before, inside and after an area of a lower layer keeps that area on the same text (verifies spec: LYR#areas)

## Stack and composition

- [x] A new document's projection is empty; every character of a projection traces to an area (verifies spec: DOC#text)
- [x] A layer applies to the projection of the layers below it in their current states (verifies spec: STK#stack)
- [x] Adding to any layer but the active one is refused (verifies spec: STK#active-layer)
- [x] A new transformation layer goes beneath floating classification layers; a fixed classification layer keeps its position as layers are added above it (verifies spec: STK#floating-classification-layers)
- [x] A floating classification area keeps marking its text as that text is edited beneath it (verifies spec: STK#floating-classification-layers)
- [x] An area above that starts or ends at a lower removal's position does not overlap it; one spanning across it does (verifies spec: STK#overlap)
- [x] An insertion overlaps nothing below it (verifies spec: STK#overlap)
- [x] With two overlapping layers both unapplied, the projection is the text without either, wholly computable (verifies spec: STK#overlap)
- [x] A floating classification area overlaps nothing below it (verifies spec: STK#floating-classification-layers)
- [x] Unapplying a layer whose areas are all free gives a wholly computable projection, equal to the stack replayed without that layer (verifies spec: STK#computability)
- [x] Unapplying a layer with one area overlapped and another free leaves the free one computed and the overlapped span uncomputable (verifies spec: STK#computability)
- [x] An area partly free and partly overlapped is computed in its free spans only (verifies spec: STK#computability)

## States and previews

- [x] "I, um, think so" with a filler layer removing "um, ": state 0 and 1 give the original, states 2 and 3 give "I think so", and the markings output has a zero-width marker at the removal in state 2 only (verifies spec: LST#transformation-layer-states, LST#markings)
- [x] A new transformation layer starts applied and unmarked, whether started by the author or by typing; a new classification layer starts marked (verifies spec: LST#initial-states)
- [x] Toggling markings on any layer never changes the projection (verifies spec: LST#changing-states)
- [x] Two overlapping layers of declared areas (a removal inside a replacement, and the reverse) give the same projection for each combination of states, whatever order they are toggled in, without duplicating or losing text (verifies spec: STK#computability)
- [x] With any layer unapplied, edits are refused (verifies spec: EDT#editability, LST#previews)
- [x] A preview reports each uncomputable span and how much text it hides (verifies spec: LST#previews)
- [x] Leaving a preview restores each layer's previous applied state and leaves the branch unchanged (verifies spec: LST#previews)
- [x] A layer of typed edits in state 0 gives the projection as it was before that layer; in state 2 it marks every change made in it (verifies spec: LST#transformation-layer-states)

## Editing

- [x] The "Mary had a little lamb" sequence produces exactly the areas in the spec's example, including the single "[small sheep]" area when the space is retyped (verifies spec: EDT#typing)
- [x] The same edits made with different timings and cursor movements produce the same areas (verifies spec: EDT#typing)
- [x] Typing with a classification layer active starts a new transformation layer on top (verifies spec: EDT#typing)
- [x] Typing an hour or more after the last edit starts a new layer; typing just under an hour does not (verifies spec: EDT#new-layers)
- [x] A layer started without a name is labelled with its start time (verifies spec: EDT#new-layers)
- [x] Replaying the operation log, as a reload does, starts no new layer (verifies spec: EDT#new-layers, DOC#keeping-the-document)
- [x] Inserting at a floating classification boundary on the inside joins the area, on the outside does not (verifies spec: EDT#cursor-at-a-floating-boundary)
- [x] Undo and redo walk the active layer's edits; undoing them all leaves the layer without areas; lower layers are untouched (verifies spec: EDT#undo-and-redo)

## Reverting

- [x] Reverting a replacement restores its input as a new area in the active layer, and the original area is unchanged (verifies spec: REV#reverts)
- [x] Reverting a revert restores the replacement (verifies spec: REV#reverts)
- [x] Reverting a removal restores the removed text (verifies spec: REV#reverts)
- [x] Reverting an area that a later layer partly overlaps reverts only its free spans and leaves the later layer's text unchanged (verifies spec: REV#reverts)
- [x] A revert records the area it reverts (verifies spec: REV#reverts)
- [x] Reverting while a preview is showing is refused (verifies spec: REV#reverts)

## Branches and forks

- [x] Forking without a layer that nothing overlaps gives a branch with every layer above it replayed, and its projection equals the preview's (verifies spec: BRN#forking)
- [x] Forking without a layer that a layer two levels up overlaps replays the layer between and stops there, leaving out the overlapping layer and everything above it (verifies spec: BRN#forking)
- [x] Every branch a fork makes is wholly computable (verifies spec: BRN#forking)
- [x] Replayed layers record the layer they were replayed from (verifies spec: BRN#forking)
- [x] The branch forked from is unchanged in the model after forking (verifies spec: BRN#branches)
- [x] Typing after a fork goes into the new branch's active layer (verifies spec: BRN#branches)
- [x] Forking without only the top layer gives the new branch a copy of its active layer, so editing it leaves the old branch alone (verifies spec: BRN#branches)
- [x] Floating classification layers are kept, with their areas, when replay stops at a conflicting layer (verifies spec: BRN#forking)
- [x] Forking with nothing unapplied is refused

## Document

- [x] An operation log replayed from scratch gives the same branches, layers, states and edit history as before (verifies spec: DOC#keeping-the-document)
- [x] Export matches the projection with each layer's current effect, identical whatever the markings (verifies spec: DOC#export)
- [x] Export is refused while the projection is only partly computable (verifies spec: DOC#export)

## Properties

- [x] Over random sequences of typing, declaring, toggling, reverting and forking: saving a document's state and restoring it gives the same document (verifies spec: DOC#keeping-the-document)
- [x] A damaged saved state is refused, not opened (verifies spec: DOC#keeping-the-document)
- [x] Over random sequences of typing, declaring, toggling, reverting and forking: no text is lost or duplicated, every branch is wholly computable, markings never change the projection, and replaying the log reproduces the state exactly
