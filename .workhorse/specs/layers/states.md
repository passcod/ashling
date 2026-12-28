---
id: LST
---

# Layer states and previews

Applies to the states a [layer](../overview.md#layer) can be put in, what the editor shows in each, and how it shows a document while a layer is unapplied.

## Transformation layer states

A transformation layer has two independent settings: its effect, applied or unapplied, and its markings, shown or hidden.
A transformation layer MUST be in one of these four states:

| state | effect | markings | the editor shows, for the layer's areas |
| --- | --- | --- | --- |
| 0 | unapplied | hidden | each area's input, unmarked |
| 1 | unapplied | shown | each area's input, marked |
| 2 | applied | shown | each area's output, marked |
| 3 | applied | hidden | each area's output, unmarked |

Turning a layer off is moving it to state 0, and turning it on is moving it back to an applied state.
Every [area](../overview.md#area) of a layer MUST follow its layer's state.

## Classification layer states

A classification layer has only its markings setting, shown or hidden, since classifying never changes text.

## Initial states

A new transformation layer MUST start in state 3, applied with its markings hidden.
A new classification layer MUST start with its markings shown.

> [!NOTE]
> Most of the time the author wants to write without every new word being marked. A classification has no effect on the text, so with its markings hidden there would be no sign that it had been made.

## Changing states

The author MUST be able to put any layer in any of its states at any time.
Changing whether a layer's markings are shown MUST NOT change the [projection](../overview.md#projection).

## Markings

Each layer's markings MUST be distinguishable from every other layer's.
Where an applied transformation area's output is empty and its layer's markings are shown, the editor MUST show a zero-width marker at the area's position.
When the author hovers over or selects a marked range, the editor MUST show which layer and area it belongs to.
For a transformation area, the editor MUST also show the text on the other side of it: the input where the output is shown, and the output where the input is shown.
Where an area's text is long, the editor MUST show only an excerpt of it.
A cursor in a marked range with no text selected MUST NOT count as selecting that range.

## Previews

While any layer of the active [branch](../overview.md#branch) is unapplied, the editor MUST show the document as a read-only [preview](../overview.md#preview) of the projection.
A preview MUST show every [computable](../overview.md#computable) span of the projection.
A preview MUST hide each uncomputable span completely, and MUST show an obvious indicator in its place.
The indicator SHOULD give an estimate or visualisation of how much text is unavailable there.

Leaving a preview MUST return every layer turned off for it to the applied state it was in before, and MUST leave the active branch unchanged.
From a preview, the author MUST be able to [fork](branches.md#forking) without the unapplied layers.

> [!NOTE]
> A preview lets the author inspect the document with a layer several levels down unapplied, even where some unrelated passage depends on that layer in a way that cannot be untangled. Only the passages that depend on it are hidden.
