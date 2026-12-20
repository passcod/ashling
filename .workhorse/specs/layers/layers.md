---
id: LYR
---

# Layers and areas

Applies to what a [layer](../overview.md#layer) is, what its [areas](../overview.md#area) hold, and how areas within one layer combine.

## Layers

A layer has a name and a kind, which is either transformation or classification.
A layer MUST hold only areas of its own kind, and MAY hold any number of them.

The editor MUST treat every layer alike in the [stack](../overview.md#stack), whatever made it.

> [!NOTE]
> Every layer is made by the author for now. Cleanup and classification models are expected to make layers later, and those take their place in the stack like any other.

## Areas

An area covers a bounded range of the text its layer applies to, from a start position to an end position.
An area's start and end MAY be the same position, in which case the area is zero-width.
An area's range MUST stay attached to the same text as edits are made elsewhere in the document.
Areas within one layer need not be contiguous, and need not cover the whole text.

### Transformation areas

A transformation area holds an input, the text in its range, and an output, the text it produces in place of that input.

| transformation | input | output |
| --- | --- | --- |
| insertion | empty | not empty |
| removal | not empty | empty |
| replacement | not empty | not empty |

A transformation area MUST keep both its input and its output whatever state its layer is in.

### Classification areas

A classification area marks its range without changing it: its output is its input.

A classification layer is unary: the layer is the class, and its areas are the text in that class.
The editor MUST NOT attribute a class to text that no area of a classification layer marks.

> [!NOTE]
> A layer named "author commentary" marks the commentary; it does not sort text into narrative and commentary. Narrative would be a layer of its own.

## Merging within a layer

Two areas of the same layer MUST NOT touch or overlap.
When an area would touch or overlap another area of the same layer, the editor MUST merge the two into one area.
A merged transformation area's input MUST be the text its combined range had before either area applied, and its output MUST be the text the two produced together.
A merged classification area MUST cover the combined range of the two.

Areas of different layers MAY touch and overlap.
