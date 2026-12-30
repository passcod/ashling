---
id: SAV
---

# Saved form

Applies to the form in which a whole document is written to a file, and in which any implementation reads one back.

## File

A document file MUST be a JSON object in UTF-8 with these fields.
Its name SHOULD end in `.ashling`.

| field | holds |
| --- | --- |
| `format` | the string `ashling` |
| `title` | the document's title, or an empty string when it has none |
| `version` | the number `3`; `2` when the document has no [named styles](#named-styles); or `1` when it has no [formatting](#formatting) and no style of its own either |
| `document` | the [document](#document) |

A reader MUST refuse a file whose `format` or `version` is anything else.
A document MUST NOT be written as a version that lacks something it has.
A reader MUST ignore fields it doesn't know.
A reader MUST refuse a file it can't restore in full.

## Characters

Every character ever put in a document has a number, counting from 0 in the order they were created, and keeps it for good.
A character is one Unicode scalar value.
Lists and sets of characters are written as runs: an array of pairs `[first, count]`, each standing for `count` consecutive numbers starting at `first`.
A list's runs MUST be in the list's order, and a set's runs MUST be in ascending order.
Every character referred to MUST exist.
A list or set MUST NOT hold more than 16,777,216 characters.

## Document

| field | holds |
| --- | --- |
| `atoms.chars` | every character, in order of creation, as one string |
| `atoms.order` | runs: every character exactly once, in the order they stand in the text, whether or not any layer still shows them |
| `layers` | every [layer](../overview.md#layer) of every branch; a layer's number is its place in this array |
| `branches` | every [branch](../overview.md#branch); a branch's number is its place in this array |
| `active` | the number of the active branch |
| `style` | an object from each [setting](../editing/formatting.md#document-style) the document has to its value; MAY be left out when empty |
| `styles` | its [named styles](#named-styles); MAY be left out when empty |

## Layers

| field | holds |
| --- | --- |
| `id` | the layer's number |
| `name` | the name the author gave it, or null |
| `startedAt` | when it was started |
| `origin` | the number of the layer this one was replayed from, or null |
| `content` | what it holds, below |
| `formats` | its [formatting](#formatting); MAY be left out when empty |
| `history` | its [edits](#edits), oldest first |
| `done` | how many of those edits are in effect; the rest have been undone and can be redone |
| `lastEditAt` | when it was last edited, or null |
| `finished` | true for a layer the editor made whole, which the author's changes don't go in; MAY be left out when false |

Times are in milliseconds since the Unix epoch, UTC.

A layer's `content` is an object with exactly one of these fields.

| field | holds |
| --- | --- |
| `transformation` | `removed`, runs of the characters it removes from the text beneath it, and `created`, runs of the characters it adds |
| `fixed` | `marked`, runs of the characters a fixed classification layer marks |
| `floating` | `areas`, an array of [bounds](#bounds), one for each area of a floating classification layer |

## Bounds

A floating classification area is written as an object whose `start` and `end` are the numbers of the first and last characters it covers.
`start` MUST NOT stand after `end` in `atoms.order`.

## Formatting

A transformation layer's formatting is an array with an object for each value it gives a property.

| field | holds |
| --- | --- |
| `property` | the property's name |
| `value` | its value, or an empty string where the layer takes the property away |
| `paragraph` | true where it formats paragraphs and not text; MAY be left out when false |
| `atoms` | runs of the characters formatted; for a paragraph, the U+000A that ends the paragraph before it |
| `start` | true where it formats the document's first paragraph, which no character comes before; MAY be left out when false |

A layer MUST NOT give one character, or one paragraph, two values for a property.
Characters that no layer shows any more MAY be among those formatted.

## Named styles

Every [named style](../editing/formatting.md#named-styles) ever defined in a document has a number, which is its place in the document's `styles`.
Text that has it is formatted with that number, in decimal, as the value of the property `style`.

| field | holds |
| --- | --- |
| `name` | the style's name |
| `look` | an object from each property it gives a value to that value |
| `removed` | true for one the author removed; MAY be left out when false |

## Edits

| field | holds |
| --- | --- |
| `at` | when it was made |
| `removed` | runs of the characters of the text beneath that it removed, or marked in a fixed classification layer |
| `killed` | runs of the characters its own layer had created that it deleted, or had marked that it unmarked in a fixed classification layer |
| `created` | runs of the characters it created |
| `floating` | changes it made to floating classification layers: an array of objects with the `layer`'s number, and its areas' [bounds](#bounds) `before` and `after` |
| `formatted` | changes to its layer's [formatting](#formatting), in order: an array of objects with the `property`, `paragraph`, `atoms` and `start` of what changed, and the value `from` which and `to` which, each null for none in this layer |
| `revert` | for a [revert](../editing/reverting.md#reverts), the `layer` and `area` it reverted, with that area's `input` and `output` as text |

Every field but `at` MAY be left out when it is empty.

## Branches

| field | holds |
| --- | --- |
| `id` | the branch's number |
| `parent` | null for the first branch; for a fork, an object with the number of the `branch` it was forked from and `leftOut`, the numbers of the layers left out |
| `stack` | the numbers of its layers, bottom to top, with every floating classification layer last |
| `states` | an object from each layer's number to its state |

A state has three fields, each true or false: `applied`, `shown` for whether the layer's markings are shown, and `shownBefore` for whether they were shown when the layer was last unapplied.
`states` MUST hold a state for every layer in `stack`.
