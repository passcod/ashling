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

Formatting can be stored on each character, or as a range over the text.

Take three layers: the first has "red strawberries", the second makes it bold, and the third changes "red" to "green".

| | on each character | as a range |
| --- | --- | --- |
| with all three applied | **green strawberries**, if "green" copies the bold of what it replaces | **green strawberries** |
| the bold layer turned off | **green** strawberries: the copy is still bold | green strawberries |
| the edit turned off or reverted | **red strawberries** | **red strawberries** |

A range is right each time. It says "from here to here is bold", and is true of whatever is between, whichever layer put it there. It is how notes already follow their text through edits.

The rules that follow from it:

1. Making something bold is an edit like any other. It goes in the active transformation layer, can be undone and reverted, and turns off with its layer.
2. A formatting area holds a range, one property (such as bold), and whether it turns it on or off. "Not bold" has to be possible, to undo part of what a lower layer made bold.
3. Where several layers say something of the same text, the topmost applied one wins, for each property on its own. Bold and italics never affect each other.
4. Formatting never makes text depend on it. Turning off a layer that only formats hides nothing in the preview, and turning off one that edits text never conflicts because of formatting above it.
5. Replacing all of a bold passage by typing over it leaves the new text bold. Deleting it all removes the formatting with it, and undo brings it back.
6. Where text is typed at the edge of a range, it takes the format of the character before it, as in other editors: at the end of a bold phrase it goes on being bold, at the start it doesn't. Turning bold off first, and then typing, stops it.
7. Copied text takes its formatting along, as it does its classifications.

Rule 6 has the range of a lower layer grow when an upper one types at its end. The other way is for the upper layer to have a range of its own, but then turning off the layer that made the phrase bold would leave the last few letters bold.

## Formatting of paragraphs

Headings, quotations and the like apply to a whole paragraph and not to part of one. They work by the same rules with one difference: the range is tied to the paragraph, by the character that ends it. Splitting a heading in two leaves the first part a heading and makes the second an ordinary paragraph.

## Open questions

- [ ] **Q1. Which formats.** Which are needed for parts of a sentence? Suggested: italics and bold to start with, then underline and strikethrough if they are missed. No fonts, sizes or colours.
- [ ] **Q2. Which kinds of paragraph.** Suggested: chapter and section headings, and a scene break; then quotations. Alignment only if it is missed.
- [ ] **Q3. Turning formatting off with its layer.** Should bold made during an editing session belong to that session's layer, as in rule 1, or should formatting be apart from the layers, so that turning a layer off never changes it? Suggested: in the layer.
- [ ] **Q4. Look of paragraphs.** A gap between paragraphs, or an indented first line as in a printed novel? Built with a gap. It could be a setting of the view, as nothing in the document depends on it.
