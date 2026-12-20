---
id: BRN
---

# Branches and forks

Applies to how a document's [stack](../overview.md#stack) forks into [branches](../overview.md#branch), and how the layers above a fork point are replayed.

## Branches

A document's history is a tree of branches, each a stack of [layers](../overview.md#layer), sharing the layers below the point at which they forked.
Exactly one branch MUST be active.
The active branch is the one the editor shows, the one edits go into, and the one export reads.
When a branch becomes active, its [active layer](../overview.md#active-layer) MUST become the layer edits go into.

The editor MUST keep a branch unchanged when the author forks away from it.

## Forking

A fork starts from the active branch's stack at a layer, leaves that layer out, and replays the layers above it in order onto what remains.
Replaying a layer MUST re-anchor its [areas](../overview.md#area) in the text the new stack produces beneath it.
Replay MUST stop at the first layer whose areas cannot all be re-anchored with the [projection](../overview.md#projection) remaining wholly [computable](../overview.md#computable).
That layer, and every layer above it, MUST be left out of the new branch.
A new branch MUST therefore be wholly computable.

Forking MUST make the new branch the active branch.
Each replayed layer MUST record the layer it was replayed from.

> [!NOTE]
> When nothing overlaps the layer left out, replay reaches the top, and the new branch is the old one without that layer.
