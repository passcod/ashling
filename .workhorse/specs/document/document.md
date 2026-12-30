---
id: DOC
---

# Document

Applies to a document's text, the author's collection of documents, how they are kept between visits, and how they leave and enter the editor.

## Text

A document's text is a sequence of characters, two of which give it its shape: U+000A ends a paragraph, and U+2028 starts a new line in the same paragraph.
The editor MUST show where a new paragraph starts differently from where a new line does.
A document MUST start empty.
All of a document's text and its [formatting](../editing/formatting.md) MUST come from its [layers](../overview.md#layer).

## Plain text

Where a document's text leaves the editor as plain text, there MUST be an empty line between paragraphs, one more for each empty paragraph between them, and a line break for each new line in a paragraph.

Plain text has no formatting.

Where plain text is put in a document, empty lines MUST be read in the same way, and any other line break as a new line in the paragraph.
Where it has no empty lines, each line break MUST be read as starting a new paragraph.

> [!NOTE]
> Without empty lines there is no telling which is meant, and most programs give each paragraph one line when copied from.

## Documents

The author MUST be able to keep any number of documents, and to start a new one at any time.
The editor MUST list them with the most recently edited first.
Each document MUST have an address of its own, so that reloading, or returning to that address, opens the same document.

The author MUST be able to give a document a title, change it and remove it.
A document without a title MUST be shown by the first few words of its text.
The editor MUST NOT make up a title.

## Deleting

The author MUST be able to delete a document.
A deleted document MUST be kept for 30 days, during which the author MUST be able to see that it was deleted and restore it unchanged.
A document MUST NOT be deleted while it is open in another tab.

## Keeping the document

The editor MUST save every change as it happens, without the author asking.
Where a change can't be saved, the editor MUST tell the author, and MUST keep trying to save it.
Reloading MUST restore the document's branches, layers, layer states and the active layer's edit history exactly.
Reloading MUST NOT change any layer.
The time to open a document MUST grow no faster than in proportion to its size.
The editor MUST NOT discard any saved record of a document until it has checked that what replaces it restores the same document.
The editor MUST NOT let a document be changed from two places in the same browser at once: while it is open in one tab, another MUST say so rather than open it, and MUST open it once the first is closed.
The editor SHOULD ask the browser not to discard its saved documents when storage runs short.

## Working offline

Once it has been opened with a connection, the editor MUST open and work fully without one.
The editor MUST NOT mix parts of different versions of itself.
When a newer version of the editor is ready, it MUST tell the author, and MUST NOT switch to it until the author chooses to or next opens the editor.

## Export

The author MUST be able to export the active [branch](../overview.md#branch)'s [projection](../overview.md#projection) as [plain text](#plain-text) or in any of the [formatted forms](#formatted-forms).
Export MUST use each layer's current effect, and MUST NOT depend on whether any layer's markings are shown.
While some text is [hidden](../layers/states.md#hiding-classified-text), export MUST still include it unless the author chooses to leave it out, which they MUST be able to do.
Export MUST NOT be available while the projection is only partly [computable](../overview.md#computable).

## Formatted forms

The author MUST be able to export as Markdown (CommonMark), LaTeX, Typst, a Word document (`.docx`) and an OpenDocument text (`.odt`).
In each, all of the text MUST be there, in its paragraphs and lines, and no character of it MUST be read as markup.
Headings, scene breaks and [formatting](../editing/formatting.md) MUST be kept as far as the form has a way to say them, and otherwise left out.

| form | what it keeps |
| --- | --- |
| Markdown | bold, italics, strikethrough, underline, monospaced type; a named style as those of its look |
| LaTeX | everything, with each named style as a command of its own |
| Typst | everything, with each named style as a function of its own |
| Word, OpenDocument | everything, with each named style as a character style of the same name |

In LaTeX, Typst, Word and OpenDocument, paragraphs MUST be set apart and scene breaks MUST look as the [document's style](../editing/formatting.md#document-style) says.
In Typst, Word and OpenDocument, headings MUST be the program's own, and the document's title MUST be given as the file's title and not added to the text.

## Document files

The author MUST be able to save a whole document to a file, in the [saved form](saved-form.md), and to load such a file.
Loading a file MUST make a new document, and MUST NOT change any document already there.
The loaded document MUST have the same title, branches, layers, layer states and edit histories as the one saved.
The editor MUST refuse a file it can't read in full, and MUST say so.
