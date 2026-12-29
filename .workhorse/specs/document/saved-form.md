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
| `version` | the number `1` |
| `document` | the [document](#document) |

A reader MUST refuse a file whose `format` or `version` is anything else.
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

## Layers

| field | holds |
| --- | --- |
| `id` | the layer's number |
| `name` | the name the author gave it, or null |
| `startedAt` | when it was started |
| `origin` | the number of the layer this one was replayed from, or null |
| `content` | what it holds, below |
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

## Edits

| field | holds |
| --- | --- |
| `at` | when it was made |
| `removed` | runs of the characters of the text beneath that it removed, or marked in a fixed classification layer |
| `killed` | runs of the characters its own layer had created that it deleted |
| `created` | runs of the characters it created |
| `floating` | changes it made to floating classification layers: an array of objects with the `layer`'s number, and its areas' [bounds](#bounds) `before` and `after` |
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
