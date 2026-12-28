---
status: draft
---

# Proof of concept feedback

Questions and observations from using the layered editor proof of concept, parked until the author has tried it properly and formed an opinion.

## Feedback

From the author's first go with typing and transformation layers; fixed and floating classifications are still to be tried.

- With the active layer marked, the panel repeated its whole text while typing and pushed the layer controls down. Colour and hovering already say which layer marked text belongs to, so the panel no longer lists areas at all.
- The active layer is mostly not wanted marked. New transformation layers now start with their markings hidden.
- There was no room for the name in the new layer form. Its fields are now stacked.
- Replacing a selection from the panel had no purpose over typing or deleting, and did the same thing underneath. The control is gone.
- Hovering marked text showed two tooltips, one hiding the other. Only the editor's own is left.
- Reverting a selection is not the right control, wherever it sits: it doesn't say what the text goes back to. It is gone from the editor, see Q8.

## Open questions

Q1 to Q5 are Q30 and Q32 to Q35 from the [proof of concept working doc](../layered-editor-poc/working-doc.md#open-questions).

- [ ] **Q1. Choosing between versions of a span.** For later: the proof of concept has no way to choose. When an applied layer's span doesn't apply cleanly and the author picks the branch's version, is that span dropped from the applied layer (its copy is edited), or kept and marked as not applied? The first keeps the rule that a branch is wholly computable without exceptions; the second keeps more of what the layer was.
- [ ] **Q2. Which classification layers float.** All of them, the author's choice per layer, or decided by what kind of classification it is? The build makes it the author's choice when creating the layer.
- [ ] **Q3. Floating layers and toggling.** When a layer beneath a floating classification is toggled or forked out, a floating area's bounds may fall in text that is no longer there. Does it shrink to what remains, disappear when nothing remains, and does any of this count against the document being computable? The build keeps whatever of the area's text remains, doesn't show the area when none remains, and doesn't count it against computability.
- [ ] **Q4. Edits across a floating boundary.** When an edit replaces text that straddles a floating area's boundary, does the new text fall inside the area, outside it, or split at some point? Likewise deleting all of an area's text: does the area remain as a zero-width point, or go? The build puts the new text inside the area, and removes an area whose text is all deleted.
- [ ] **Q5. Cursor side when the boundary isn't visible.** With the layer's markings off, the author can't choose a side. Which side does an insertion land on: inside, outside, or whichever side the cursor came from? The build lands it outside the area.
- [ ] **Q6. Partly overlapped replacements.** How should a partly overlapped replacement behave when reverted or unapplied? See [below](#partly-overlapped-replacements).
- [ ] **Q7. Markings of new classification layers.** Should a new classification layer start unmarked too, as transformation layers do? The build starts it marked, since classifying text would otherwise show nothing.
- [ ] **Q8. Whether and how to offer reverting.** Is reverting part of a layer worth having, beyond undo, retyping, and unapplying or forking out the whole layer? If it is, what makes clear what the text goes back to? A selection can touch several areas in several layers, each with its own earlier text. One thought was something that pops up on selecting text. Another was to show, while previewing without a layer, the difference between that and the normal text, and work from there. Neither is convincing yet: to be decided after more use. The [reverting spec](../../specs/editing/reverting.md) and the core still have the operation, with nothing in the editor offering it.

### Partly overlapped replacements

A replacement is currently modelled as a removal of its input plus an insertion of its output.
Overlap is worked out per piece: an output atom is overlapped when a later applied layer removes or marks it, but the input block is only overlapped when a later applied area spans across it.

For example, starting from "the cat sat", one layer replaces "cat sat" with "dog ran", then a later layer replaces "ran" with "slept".
Reverting the first layer removes only "dog " (the free part of its output) and brings back all of "cat sat", giving "the cat satslept".
Unapplying the first layer has the same issue: its input comes back next to the later layer's text.
The model test `reverting_a_partly_overlapped_area_reverts_only_its_free_spans` encodes this behaviour.

Options:

- Keep it as is: the input and output are independent, and the reader sees exactly which atoms are still in play
- Treat a replacement's input as overlapped whenever any of its output is, so the whole replacement is hidden or refused together
