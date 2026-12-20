---
id: DOC
---

# Document

Applies to a document's text, how it is kept between visits, and how it is exported.

## Text

A document's text is plain text, with paragraphs separated by line breaks.
A document MUST start empty.
All of a document's text MUST come from its [layers](../overview.md#layer).

## Keeping the document

The editor MUST save every change as it happens, without the author asking.
Reloading MUST restore the document's branches, layers, layer states and the active layer's edit history exactly.
Reloading MUST NOT change any layer.

## Export

The author MUST be able to export the active [branch](../overview.md#branch)'s [projection](../overview.md#projection) as plain text.
Export MUST use each layer's current effect, and MUST NOT depend on whether any layer's markings are shown.
Export MUST NOT be available while the projection is only partly [computable](../overview.md#computable).
