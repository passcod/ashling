---
id: EDT
---

# Editing

Applies to when the document can be edited, and how the author's typing and declared areas are recorded in [layers](../overview.md#layer).

## Editability

The editor MUST accept edits only while it is not showing a [preview](../overview.md#preview), with every layer of the active [branch](../overview.md#branch) applied.

## Typing

Every change the author types MUST be recorded as transformation [areas](../overview.md#area) in the active layer.
When the active layer is a classification layer, the first typed change MUST start a new transformation layer on top of the [stack](../overview.md#stack), which becomes the active layer.

A typed change that touches or falls inside an area of the active layer MUST extend that area.
A typed change with at least one unedited character between it and every area of the active layer MUST make a new area.
How typed changes group into areas MUST depend only on their positions, not on timing or cursor movement.

> [!NOTE]
> Starting from "Mary had a little lamb", with brackets showing the active layer's areas: replacing "r" with "dd" gives "Ma[dd]y had a little lamb", one area with input "r" and output "dd". Changing that word further to "Madeleine" and "little" to "small" gives "Ma[deleine] had a [small] lamb": the first area grows to input "ry" and output "deleine", and "small" is a new area, since unedited text separates it. Changing "lamb" to "sheep" without touching the space before it makes a third area, "[sheep]"; erasing and retyping that space too would give a single area "[small sheep]" with input "little lamb".

## New layers

The author MUST be able to start a new layer at any time, choosing its kind and, for a classification layer, whether it is fixed or floating, and optionally naming it.
A layer started without a name MUST be labelled with the time it was started.
The first change typed an hour or more after the last edit to the active layer MUST start a new transformation layer.
So MUST the first change typed when the active layer is one the editor finished, such as for a [transcript](../voice/dictation.md#putting-a-transcript-in-the-document).
Reloading the document MUST NOT start a new layer.

## Declaring areas

The author MUST be able to select a range and declare a classification area there, in the active layer when it is a classification layer, or in any floating classification layer.

> [!NOTE]
> Transformation areas have no separate way to be declared: typing over a selection makes a replacement, and deleting it makes a removal.

## Cursor at a floating boundary

Where a boundary of a floating classification area falls at the cursor and that layer's markings and text are shown, the author MUST be able to place the cursor on either side of the boundary.
Text inserted with the cursor inside the boundary MUST become part of the floating area, and text inserted outside it MUST NOT.
Text inserted next to [hidden text](../layers/states.md#hiding-classified-text) MUST NOT become part of it.

## Undo and redo

The editor MUST keep the individual edits made in the active layer as that layer's edit history.
Undo and redo MUST act on the active layer's edit history only, and MUST NOT act on a layer the editor finished.
Undoing every edit in the active layer MUST leave it without areas.
