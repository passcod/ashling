---
id: STK
---

# Stack and composition

Applies to how a document's [layers](../overview.md#layer) are ordered, what text each applies to, which layer is active, and when the text a stack produces can be computed.

## Stack

A [branch](../overview.md#branch)'s layers MUST form an ordered [stack](../overview.md#stack).
The bottom layer applies to empty text.
Every other layer MUST apply to the text produced by all the layers below it, in their current states, and its [areas](../overview.md#area) MUST be anchored in that text.
The text the whole stack produces is the [projection](../overview.md#projection).

A new layer MUST go on top of the stack, beneath any [floating classification layers](#floating-classification-layers).

## Active layer

The [active layer](../overview.md#active-layer) is the topmost layer of the active branch that is not a floating classification layer.
The editor MUST NOT add areas to any layer other than the active layer and the floating classification layers, except the layers of a transcript while [more of it](../voice/dictation.md#writing-while-recording) is put in.
Putting more of a transcript in MUST NOT change or remove anything that a layer above its layers added, removed or marked.

> [!NOTE]
> Every layer below the active one has layers anchored in its output, so adding to it would change the text those layers were written against. Nothing is anchored on a floating classification layer, so adding to one changes nothing else.

## Floating classification layers

A classification layer is either fixed or floating, as chosen when it is created.
A fixed classification layer MUST keep its position in the stack as layers are added above it.
A floating classification layer MUST stay above every layer that is not floating, as layers are added beneath it.
A floating classification area MUST mark whatever text lies between its bounds in the text the layers beneath it produce.
A floating classification area that marks nothing, as what it marked isn't in that text for now, MUST NOT take in text typed or put in there.
A floating classification area MUST NOT count as [overlapping](#overlap) anything below it.

> [!NOTE]
> A fixed classification describes the text as it was when the classification was made. A floating one keeps describing the text as it is edited: commentary is still commentary after it has been corrected.

## Overlap

An area affects the text in its range.
A span of an area is [overlapped](../overview.md#overlapped) where an area of a layer above it affects the same text, and [free](../overview.md#free) where no area of a layer above it does.
An area depends on a lower area exactly where it overlaps it, character by character.

Where a lower area removed text, the zero-width position it leaves MUST count as overlapped only by an area above whose range spans across that position.
An area above that only starts or ends at that position MUST NOT count as overlapping it.
An insertion MUST NOT count as overlapping anything below it.
An area of an unapplied layer MUST NOT count as overlapping anything below it, since its effect is not there for anything to depend on.

## Computability

Each layer above another was written against that layer applied.
Where a layer is unapplied, the spans of its areas that are free MUST be [computable](../overview.md#computable): the text the layers above produce there carries up unchanged.
The spans of its areas that are overlapped are uncomputable, since something above was written against what they did.

A projection is wholly computable when it has no uncomputable span, and partly computable otherwise.
The editor MUST compute every computable span of a projection exactly.
The editor MUST NOT show any text for an uncomputable span.
