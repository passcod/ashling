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
The editor SHOULD ask the browser not to discard its saved documents when storage runs short.

## Working offline

Once it has been opened with a connection, the editor MUST open and work fully without one.
The editor MUST NOT mix parts of different versions of itself.
When a newer version of the editor is ready, it MUST tell the author, and MUST NOT switch to it until the author chooses to or next opens the editor.

## Export

The author MUST be able to export the active [branch](../overview.md#branch)'s [projection](../overview.md#projection) as plain text.
Export MUST use each layer's current effect, and MUST NOT depend on whether any layer's markings are shown.
Export MUST NOT be available while the projection is only partly [computable](../overview.md#computable).
