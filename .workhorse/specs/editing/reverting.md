---
id: REV
---

# Reverting an area

Applies to restoring a transformation [area](../overview.md#area)'s input as a new edit.

## Reverts

The author MUST be able to revert any transformation area of the active [branch](../overview.md#branch) while the document is [editable](editing.md#editability).
For any layer whose [markings](../layers/states.md#markings) are shown, the author MUST be able to revert together all of the layer's areas that a selection touches.
A revert MUST add an area to the [active layer](../overview.md#active-layer) whose input is the reverted area's current output and whose output is its input.
When the active layer is a classification layer, reverting MUST start a new transformation layer first, as typing does.

Where the reverted area is wholly [free](../overview.md#free), the revert MUST cover the whole area.
Where the reverted area is partly [overlapped](../overview.md#overlapped), the revert MUST cover only its free spans, and MUST leave its overlapped spans, and the text written over them, unchanged.

The reverted area MUST remain unchanged in its layer.
A revert area MUST record which area it reverts.
A revert area MUST itself be revertible like any other transformation area.

> [!NOTE]
> Reverting is an edit and changes the projection for good; turning a layer off is a view and changes nothing.
