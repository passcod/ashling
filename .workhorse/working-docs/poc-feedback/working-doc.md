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

So if a layer replaces "small" with "little", and a later layer changes "little" to "tiny" only in part (say "litt" to "t"), then unapplying the first layer hides the overlapped output but brings back "small" next to the later layer's text, rather than hiding the whole replacement.
The same applies to reverting it.
The model test in `reverting.rs` that expects "the cat satslept" encodes this behaviour.

Options:

- Keep it as is: the input and output are independent, and the reader sees exactly which atoms are still in play
- Treat a replacement's input as overlapped whenever any of its output is, so the whole replacement is hidden or refused together
