# Paragraphs and formatting

How documents hold the shape of prose: paragraphs, line breaks, bold, italics and the like, while keeping every layer independent of what is edited above it.

## Paragraphs and line breaks

Enter starts a new paragraph.
Shift+Enter starts a new line in the same paragraph.

Both are single characters in the text, different from each other. Splitting a paragraph is inserting a character and joining two is removing one, so layers, areas, undo and reverts work on them with nothing new.
The character for a paragraph is the one documents already have at the end of each line, so existing documents stay as they are: what was a line is now a paragraph. Where blank lines were used to separate paragraphs, each blank line is now an empty paragraph, which looks like a larger gap.

## Why not markup

With Markdown or the like underneath, bold is characters in the text (`**red strawberries**`), and they go wrong with layers in three ways:

- Removing one of the two marks, or turning off a layer that holds only one, makes everything after it bold or shows the asterisks.
- Making a phrase bold in one layer and changing its edge in another makes the second depend on the first, though neither has anything to do with the other.
- Two layers that each make something bold write two sets of marks, which don't nest.

So formatting is stored as itself, beside the text and not in it. Markdown can still be a way to export, and to type (`*like this*`) for those who want it.

## Formatting as ranges

Formatting can be stored on each letter by itself, or as a range over the text.

Take three layers: the first has "red strawberries", the second makes it bold, and the third changes "red" to "green".

| | on each letter by itself | as a range |
| --- | --- | --- |
| with all three applied | **green strawberries**, if "green" copies the bold of what it replaces | **green strawberries** |
| the bold layer turned off | **green** strawberries: the copy is still bold | green strawberries |
| the edit turned off or reverted | **red strawberries** | **red strawberries** |

A range is right each time. It says "from here to here is bold", and is true of whatever is between, whichever layer put it there. It is how notes already follow their text through edits.

The rules that follow from it:

1. Making something bold is an edit like any other. It goes in the active transformation layer, can be undone and reverted, and turns off with its layer.
2. A formatting change names a property (such as weight) and a value (such as bold), or no value to go back to ordinary text. That has to be possible, to undo part of what a lower layer made bold.
3. Where several layers say something of the same text, the topmost applied one wins, for each property on its own. Bold and italics never affect each other.
4. Formatting never makes text depend on it. Turning off a layer that only formats hides nothing in the preview, and turning off one that edits text never conflicts because of formatting above it.
5. Replacing all of a bold passage by typing over it leaves the new text bold. Deleting it all removes the formatting with it, and undo brings it back.
6. Where text is typed at the edge of a range, it takes the format of the character before it, as in other editors: at the end of a bold phrase it goes on being bold, at the start it doesn't. Turning bold off first, and then typing, stops it.
7. Copied text takes its formatting along, as it does its classifications.

Rule 6 has the formatting of a lower layer grow when an upper one types next to it. The other way is for the upper layer to have formatting of its own, but then turning off the layer that made the phrase bold would leave the last few letters bold.

### Stored as characters covered

What is stored is not the two ends of a range but the characters covered, each of which has a permanent identity. A character joins whatever covers its neighbour when it is typed. This behaves as a range does in every row above, and is safer: ends would have to move as the text around them is edited, and layers can be shared between branches in which that text differs. Adding a character that only one branch has changes nothing in the others.

## An open set of styles

The names of properties and their values aren't fixed by the model. The core stores and layers them without knowing what they mean, and the editor shows those it knows. So nothing is tied to what Markdown or HTML happen to have, and a new style needs no change to stored documents.

To start with: bold, italics, underline, strikethrough, small capitals, and serif, sans serif, monospace and handwritten type.

Where a font is part of the work, as when a character or a machine always speaks in its own, setting the font on each passage is the wrong level: changing one's mind means finding them all. The better form is for the author to name a style once by what it is for ("the ship's voice"), say how it looks for the document, and apply the name. This is a property whose value stands for the name; what the name looks like is defined in the document, apart from the layers.

## Formatting of paragraphs

Headings and the like apply to a whole paragraph and not to part of one. They are stored by the same rules on the character that starts the paragraph, which is the one ending the paragraph before, or the start of the document. Enter at the end or in the middle of a heading leaves the first part a heading and starts an ordinary paragraph.

## Scene breaks

A scene break is a marker: a paragraph with only an asterism (⁂) in it. Being text, it works with layers, copying and plain text export as it is. How it looks is up to the document's style: a faint line, an asterism, stars, or nothing but space.

## Document style

How paragraphs are set apart and what scene breaks look like are settings of the document. Each can be left to the author's default, which goes with their account.

## Open questions

- [x] **Q1. Which formats.** Which are needed for parts of a sentence? Italics and bold at the least, but the model mustn't be tied to a fixed set: small capitals, and fonts where they are part of the work, belong too. See [an open set of styles](#an-open-set-of-styles).
- [x] **Q2. Which kinds of paragraph.** Headings, and scene breaks as a marker whose look is a matter of style. Quotations later.
- [x] **Q3. Turning formatting off with its layer.** Should bold made during an editing session belong to that session's layer, as in rule 1, or should formatting be apart from the layers? In the layer.
- [x] **Q4. Look of paragraphs.** A gap between paragraphs, or an indented first line as in a printed novel? Either, set for each document, with a default for each author. A gap unless they say otherwise.
- [x] **Q5. Fonts by name.** Should authors be able to use particular fonts, and which? Better that styles are named by what they mean, and what each looks like is defined for the document.
- [x] **Q6. Formatting from elsewhere.** Which formats matter? Export of the whole document to Markdown, LaTeX, Typst, Word and OpenDocument, as well as plain text, each keeping what it can. Google Docs opens Word's. Copying carries formatting as rich text where that is simple, both ways, and plain text on the clipboard is never Markdown.
