---
id: FMT
---

# Formatting

Applies to how text and paragraphs are given a look or a role, how that combines across [layers](../overview.md#layer), and how a document as a whole is styled.

## Formatting of text

Formatting gives characters a value for a property, or takes it away.
The author MUST be able to format any selection.
The properties and values the editor offers are these.

| property | values |
| --- | --- |
| `weight` | `bold` |
| `slant` | `italic` |
| `underline` | `single` |
| `strike` | `single` |
| `caps` | `small` |
| `font` | `serif`, `sans`, `mono`, `hand` |
| `style` | the number of a [named style](#named-styles) |

Each but `style` can also be `none`, which is ordinary text whatever a named style says.

The editor MUST keep properties and values it doesn't know, and MUST show the text as it would without them.

## Named styles

The author MUST be able to name a style by what it is for, say how it looks, and give it to any text.
Its look is a value for any of the [properties of text](#formatting-of-text) but `style`.
Where text has a named style and a value of its own for the same property, its own MUST win.

A named style belongs to the document and not to a layer; giving it to text is formatting like any other.
Changing its name or look MUST change it everywhere it is used, and MUST NOT be undone with the document's edits.
No two named styles of a document can have the same name.

The author MUST be able to make a named style from a selection, which takes its look from the formatting all of the selection has, in place of that formatting.

The author MUST be able to remove a named style.
Text that has it MUST then show without it.
Giving a new style the name of a removed one MUST bring that one back, with the new look, wherever it was used.

> [!NOTE]
> A ship that always speaks in monospaced type is given the style "Ship's voice". Making the ship speak in small capitals is then one change, however often it speaks.

## Formatting of paragraphs

A paragraph can be given values for properties in the same way, which apply to all of it.
The author MUST be able to do so to every paragraph a selection touches.

| property | values |
| --- | --- |
| `heading` | `1` for a chapter, `2` for a section |

A new paragraph started at the end of a formatted one or within it MUST NOT be formatted.
A new paragraph started in front of a formatted one's text MUST leave that text formatted.
Joining two paragraphs MUST keep the formatting of the first, unless it is empty.

## Formatting and layers

Formatting MUST be recorded in the [active layer](../overview.md#active-layer), starting a new transformation layer where typing would.
It is an edit, and MUST be undone and redone like any other.
While a layer is unapplied, its formatting MUST NOT show.

Where several applied layers format the same text, the topmost MUST win, for each property on its own.
Taking a value away MUST win over a lower layer that gives it.

Formatting MUST NOT count as [overlapping](../layers/stack.md#overlap) anything, and MUST NOT make any text uncomputable or stop a layer from being replayed.
While a layer's [markings](../layers/states.md#markings) are shown, the editor MUST mark what it formats.

> [!NOTE]
> One layer has "red strawberries", another makes that bold, and a third changes "red" to "green". With all three, "green strawberries" is bold. Without the second, none of it is. Without the third, "red strawberries" is.

## Text put in

Text typed in place of other text MUST be formatted as the first character it replaces was.
Other text typed MUST be formatted as the character before it is, or at the start of a paragraph as the one after it.
It MUST stay so in the layers that format that character: unapplying one takes the formatting from both.
The author MUST be able to choose other formatting before typing, which applies to what they type there.

Text [copied](editing.md#copying-and-pasting) in the editor MUST take its formatting with it.
Where it has none, it MUST be formatted as if typed.
[Named styles](#named-styles) it has MUST go with it: in a document that has one of the same name, that one is used as it looks there, and otherwise the style is added.

## Scene breaks

A paragraph whose only character is U+2042 is a scene break.
The author MUST be able to put one in at the cursor.
The editor MUST show it according to the [document's style](#document-style), and not as text.

## Document style

A document can have a value for each of these settings.

| setting | values | how it looks |
| --- | --- | --- |
| `paragraphs` | `gap` | a gap between paragraphs |
| | `indent` | the first line of each paragraph is indented, except after a heading or a scene break and at the start |
| `sceneBreaks` | `line` | a faint line |
| | `asterism` | an asterism |
| | `stars` | three stars in a row |
| | `space` | only space |

The author MUST be able to choose each for a document, or leave it to their default.
They MUST be able to choose their defaults, which MUST follow them to every device that is signed in to their account.
Until they do, the defaults are `gap` and `line`.
Style belongs to the document and not to a layer: it MUST be kept, saved and [synced](../document/syncing.md) with the document, and MUST NOT be undone with its edits.
