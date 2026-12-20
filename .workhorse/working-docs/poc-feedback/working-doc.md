---
status: draft
---

# Proof of concept feedback

Questions and observations from using the layered editor proof of concept, parked until the author has tried it properly and formed an opinion.

## Open questions

- [ ] How should a partly overlapped replacement behave when reverted or unapplied?

### Partly overlapped replacements

A replacement is currently modelled as a removal of its input plus an insertion of its output.
Overlap is worked out per piece: an output atom is overlapped when a later applied layer removes or marks it, but the input block is only overlapped when a later applied area spans across it.

For example, starting from "the cat sat", one layer replaces "cat sat" with "dog ran", then a later layer replaces "ran" with "slept".
Reverting the first layer removes only "dog " (the free part of its output) and brings back all of "cat sat", giving "the cat satslept".
Unapplying the first layer has the same issue: its input comes back next to the later layer's text.
The model test `reverting_a_partly_overlapped_area_reverts_only_its_free_spans` encodes this behaviour.

Options:

- Keep it as is: the input and output are independent, and the reader sees exactly which atoms are still in play
- Treat a replacement's input as overlapped whenever any of its output is, so the whole replacement is hidden or refused together
