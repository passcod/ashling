---
id: ASH
---

# Ashling

Ashling is a writing instrument whose documents are built from non-destructive, overlapping layers, which the author can inspect, toggle and revert without losing anything.
Applies to the conventions and terms all of Ashling's specifications share.

## Requirements notation

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL in Ashling's specifications are to be interpreted as described in BCP 14 ([RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174)) when, and only when, they appear in all capitals, as here.

## External documents

| document | what it covers |
| --- | --- |
| [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) | the requirement keywords above |

## Terminology

### Layer

A named set of [areas](#area) of one kind, transformation or classification, applied to the text beneath it.
Defined in [LYR](layers/layers.md#layers).

### Area

A bounded range of a layer's text, holding an input and an output.
Defined in [LYR](layers/layers.md#areas).

### Stack

The ordered layers of a [branch](#branch), each applying to the text produced by those below it.
Defined in [STK](layers/stack.md#stack).

### Projection

The text a whole stack produces, with each layer in its current state.
Defined in [STK](layers/stack.md#stack).

### Active layer

The layer edits go into: the topmost layer that is not a floating classification layer.
Defined in [STK](layers/stack.md#active-layer).

### Overlapped

Said of a span of an area that an area of a layer above it affects.
Defined in [STK](layers/stack.md#overlap).

### Free

Said of a span of an area that no area of a layer above it affects.
Defined in [STK](layers/stack.md#overlap).

### Computable

Said of a span of a projection whose text can be worked out with the layers' current states.
Defined in [STK](layers/stack.md#computability).

### Preview

A read-only view of the document while a layer is unapplied.
Defined in [LST](layers/states.md#previews).

### Branch

One stack in a document's tree of stacks, made by forking another.
Defined in [BRN](layers/branches.md#branches).
