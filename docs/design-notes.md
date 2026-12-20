# Ashling design notes

Exploratory product concept, compiled in December 2026. Not a specification: the working docs and specs under `.workhorse/` draw on these notes and supersede them where they differ.
Technical suggestions are distinguished from requirements throughout.

## 1. Motivation and product philosophy

Writing by speaking should be a third practical input method alongside keyboard and handwriting. Different states of mind and physical situations favour different methods. The goal is to capture prose that would otherwise never be written, not to use AI to write prose on the author's behalf.

The application is a **writing instrument, not a writing assistant**. Its initial focus is fiction dictation, but its eventual writing and revision facilities should be equally useful to someone composing with a keyboard. It may help capture, recognise, classify, search, organise and track text; the author alone composes, interprets, evaluates and revises it.

### Hard boundaries

- No unsolicited literary analysis, creative suggestions, plot advice, coaching, interpretation of what the author should write, or evaluation of style or characters.
- No AI-authored passages, expansion, paraphrasing, rewriting, or stylistic “improvement” of the author's prose.
- Clean-up is intended to reconstruct what the author actually meant to type, not to substitute what the model thinks they should have said.
- Misrecognised or uncertain words must not silently disappear. Uncertainty, alternative readings, raw transcript and audio should be recoverable.
- Classifying prose and commentary is permitted because it does not change the words; classifications are reversible.
- Semantic search is permitted to retrieve evidence in response to author requests, not to reach literary conclusions or volunteer editorial advice.
- No need for the user to send dictation into a chatbot conversation. Cloud recognition and carefully constrained AI clean-up are acceptable; local processing is also worth experimenting with.
- The text must remain easy to export and independent of the application's metadata and AI services.

### AI primarily as recognition and decision-making, not generation

Much of the useful AI in this application is decision-oriented: identifying what was spoken, assigning existing material to categories, locating relevant spans, and choosing among narrowly defined operations. The user observation is that many of these tasks are better framed as decision/classification problems than as free-text generation.

- Prose versus commentary: span classification.
- Hesitation sounds, unintended repetition, false starts: span detection and a decision about whether a particular cleanup operation is appropriate.
- Punctuation and paragraphing: boundary detection and selection of an appropriate structural or punctuation operation.
- Vocabulary: contextual recognition and selection of the intended term among plausible readings, with uncertainty retained.
- Semantic retrieval: finding, ranking and optionally classifying passages or references already present in the manuscript.
- Revision coverage, author edits, history, and the application of validated transformations: primarily ordinary deterministic software, not AI tasks.

Even if an underlying generative language model is used to solve a classification or decision problem, its role and output contract need not be generative prose. Prefer structured outputs referring to existing ranges or bounded operations (labels, proposed edits, candidate terms, confidence/uncertainty and abstention where appropriate). The existing layer model can render these decisions and make them inspectable and reversible. Speech recognition and certain corrections necessarily produce text, but their purpose is faithful reconstruction of the author's input, not creative composition.

Implementation consideration: compare specialist classifiers, token/span labelling or ranking models, embeddings, rules and constrained LLM outputs as appropriate to each task; no requirement to use one general-purpose model for everything, nor to rule out generative model architectures where they help. Judge decisions for fidelity and false positives, not for how polished their generated prose sounds. Uncertain decisions should be reviewable and should not silently remove or invent content.

### AI participation modes: full, no generative AI, no AI

The application should accommodate authors who do not want to use generative AI, or any AI at all. Provide two nested opt-outs (equivalently three policy modes), independent of the display and transformation controls for individual document layers.

| Capability | Full | No generative AI | No AI |
| --- | --- | --- | --- |
| Core keyboard manuscript editor, sync, history, layers, revision coverage, manual annotations, ordinary search and export | Yes | Yes | Yes |
| Voice transcription | Yes | With compatible non-generative speech recognition | No |
| Automatic classification and decision-based cleanup | Yes | With non-generative classifiers, recognisers, rules or other permitted decision models | No AI-driven processing; manual and deterministic tools remain |
| Embedding/ranking-based semantic search | Yes | With non-generative models | No |
| Generative AI model calls, including tightly constrained cleanup and classification calls to generative models | Within the existing hard authorial boundaries | No | No |

Full mode never enables AI creative authorship, literary analysis or stylistic rewriting; the original product boundaries remain mandatory in all modes. No-generative-AI mode still allows recognition, classifiers and decision models, without using generative AI as their backend. A structured response from a generative LLM is not itself sufficient to qualify the implementation as non-generative. Determine precisely which model families/services qualify, particularly speech recognition, and make any feature limitations clear rather than silently falling back to a disallowed model. The default mode and whether policy is set per user or per project remain open.

No-AI mode is a complete standalone writing and revision instrument, not merely a disabled dictation app. The general range-layer model, manual editing and classification, session history, granular reversion and coverage tracking should not depend on model services. Disabling AI must be effective for background processing too, not just visible AI controls. Model-use policy is independent of local versus cloud processing; both can be subject to the same restrictions.

Design implication: separate the core document/editor operations from optional model-backed processing, enforce the selected policy consistently across devices and jobs, and retain provenance for machine-produced layers. A user can still manually inspect their existing text and history without AI running. How to treat previously computed AI layers when changing policy (e.g. allow inspection, optionally hide or remove their effects) is an open UX question; switching mode should not silently erase author work.

## 2. Platforms and everyday workflows

- Strong preference for a web application/PWA, usable across devices; Android is especially important. Desktop Linux (GNOME Wayland) must be practical. iOS/iPad is a secondary option.
- Primary interaction is a dedicated editor and persistent dictation recorder, rather than a system-wide voice keyboard.
- Support sustained, naturally paced composition: pauses to think must not force the user to stop and restart a recording.
- Writing by keyboard and voice should coexist. Dictation may append a draft to a document, not merely produce an isolated text snippet to copy elsewhere.
- Simultaneous manual editing while speaking is useful occasionally, but not the central requirement. More important: reading and referencing earlier passages, navigating the manuscript, and quickly fixing or annotating them.
- The user might speak a passage, complete a verification pass, speak some more, and then return to an earlier part. A session is not necessarily a single contiguous recording followed by one linear editing pass.

### Cross-device, single-author live session

The phone and computer should be usable as inputs to the same live document, not separate copies of a document that sync only when a session ends.

Typical workflow:
1. Begin dictating into the phone while walking, sitting on the couch, or somewhere a laptop would be inconvenient.
2. Open the same manuscript on the computer. Previously dictated text and ongoing transcription become visible there without export, copy/paste, or having to end the recording.
3. Sit down at the computer and revise using its hardware keyboard, even if the phone is still recording and supplying new text.
4. Continue speaking or take the phone away again. The writing session should remain continuous across the devices.
5. Either device can be used for speech or text input; they are not inherently locked to phone=microphone and computer=editor.

This is primarily **one author using several devices**, not a collaborative multi-user editor. Nevertheless, simultaneous input is a real requirement: phone-generated transcription, desktop keyboard edits, and asynchronous recognition/cleanup must not overwrite one another.

Potential interaction:
- A live shared document with an independently tracked dictation insertion point, so browsing or editing earlier text on the computer does not redirect incoming speech.
- Optional explicit “dictate here” action to move the insertion point.
- A recording-session indicator showing where recording is active and whether text is current; local device controls requiring microphone permission.
- Rapid, automatic handoff of document state; preserve pending audio and unacknowledged edits through disconnection/reconnection.
- Preserve user edits if a delayed transcription/cleanup result conflicts with them.
- Distinguish the device owning the active microphone stream from the devices displaying/editing the document. An explicit transfer could avoid accidentally capturing two microphones at once; simultaneous multiple microphone sources are not a stated requirement.

Open implementation question: server-ordered document operations, optimistic edits with revision checking, operational transformation or a CRDT could support this. A full collaborative CRDT is not assumed necessary, but single-author concurrency still needs a reliable model. Offline concurrent editing and how to reconcile it are to be decided.

## 3. Speech recognition, progressive transcription and clean-up

### Output quality target

Match or exceed the recognition quality of the best current general-purpose dictation. Preserve wording, rhythm, dialogue, intentional repetitions, unconventional syntax and voice. Technical vocabulary, unusual names and invented words must receive particular attention.

Live feedback is desirable, but the final recognition quality takes priority. A fluent long-form workflow benefits from progressive recognition and finalisation rather than forcing a stop at each passage.

### Proposed pipeline

1. Record audio reliably, independently of processing.
2. Stream speech recognition where supported, showing provisional text.
3. Finalise natural speech segments as the model stabilises or detects a completed utterance.
4. Optionally re-transcribe the original audio for a segment using a higher-accuracy model and appropriate vocabulary context.
5. Run a conservative clean-up pass incrementally, emitting non-destructive, categorised range transformations rather than overwriting the underlying words (see the layer model below). Render enabled transformations as they become available.
6. Classify prose/commentary independently if enabled.
7. Save input, processing versions, classifications and manually edited text so the author can recover them and undo changes.

These operations should run asynchronously. If a person pauses for five to ten seconds to collect their thoughts, earlier speech could already be finalised and cleaned without stopping recording. Speaking again should never wait for a processing job to finish. Display the difference between provisional, confirmed and cleaned text unobtrusively, and give meaningful feedback about backlogs, delays or errors. Previous user edits must be respected.

Technical experiment: voice activity detection plus semantic endpoint detection; natural utterance boundaries, configurable pause thresholds and a maximum segment length. A pause should not automatically mean an intended paragraph break. A small amount of previous/following context may help punctuation and dialogue. Ordinary LLMs can process complete chunks asynchronously and stream output, but it may be less disruptive to apply validated cleanup atomically. Different providers can be used at different stages. Do not commit to fixed thresholds until tested.

### Independently configurable clean-up

- Remove hesitation sounds (um, uh, ah).
- Remove accidental stutters and obvious unintended repetition (e.g. “the the the”).
- Handle false starts and spoken self-corrections conservatively; preserve uncertainty where intent is not clear.
- Automatic punctuation, including sentence boundaries and questions.
- Automatic paragraphing, independently of punctuation.
- Spoken punctuation and formatting cues (comma, full stop/period, em dash, new paragraph, quotation marks, etc.). Prefer support alongside automatic punctuation rather than mutually exclusive modes.
- Correct known names and specialist vocabulary using recognition context rather than arbitrary substitutions.
- Preserve meaningful hesitation and repetition, including dialogue. No global assumptions that words such as “like” are unwanted fillers.

These are separate options, not a ladder running from plain transcript to wholesale rewriting.

Deterministic validation could restrict automatically applied operations and present ambiguous changes for review. Keep the raw transcript and audio, and support undo/diff. Neither clean-up nor classification should silently discard unrecognised text.

### Non-destructive transformation and classification layers

The cleanup passes should output the same kind of bounded range information as the prose/commentary classifier, rather than just returning a rewritten passage. Expose these layers as a first-class part of the editor UI. This builds on the earlier idea of categorised proposed edits, making them persistent, independently reversible and inspectable.

**Layer model**

- A named layer (area category/type) contains any number of individually bounded text areas, each with a start and end. Areas need not be contiguous or cover the whole document.
- Multiple layers can overlap. A passage can simultaneously be marked as commentary, contain a proposed filler removal, and have a revision-coverage annotation.
- Distinguish removal and transformation areas. Removal is a special case of transformation whose result is empty. A transformation can instead replace the source text with a proposed result; e.g. a punctuation or spelling correction.
- Both removal and replacement preserve their original input and the proposed output. They affect the rendered document, not the recoverable underlying source. A classification-only area has no text transformation (its output equals its input).
- Each transformation area has two effect states: applied (show its result) and unapplied (show its original input). The category provides general/default states; allow individual areas to be switched independently, for example to retain an intentional hesitation in dialogue despite the general filler-removal setting.
- Layers should be named independently (e.g. hesitation fillers, repetitions, punctuation, paragraphing, terminology corrections, commentary). Avoid a single indivisible cleanup layer. Defaults can vary by category.

**Four presentation states**

Effect/application and visibility are distinct controls, yielding four useful UI states for a transformation layer. “Visible” here means *show the layer's markings*, not whether its text exists.

| State | Effect | Markings | What the editor displays |
| --- | --- | --- | --- |
| 0 — Unapplied, transparent | Off | Off | The original text as seen by this layer, without indications of affected ranges. |
| 1 — Unapplied, visible | Off | On | The original text, with the ranges identified by this layer highlighted or otherwise marked. |
| 2 — Applied, visible | On | On | The transformed result, with the affected ranges marked. Empty replacements need a visible zero-width indicator, such as a coloured vertical line at the removal point. |
| 3 — Applied, transparent | On | Off | The transformed result, without any layer markings. |

Illustrative example: for the input “I, um, think so”, the fillers layer identifies “um” (and appropriate adjacent filler punctuation/spacing if necessary). State 0 shows the original sentence normally; state 1 shows the original with the filler highlighted; state 2 shows “I think so” with a marker at the removal site; state 3 simply shows “I think so”. The author can inspect the removed material and restore it without recovering it manually from a separate raw transcript.

For routine hesitation-filler cleanup, the default should be **applied transparently**. The author normally sees clean prose, but can switch the layer to any other state to inspect, audit, or disable it. Other cleanup categories may have different defaults. A colour per layer, a hover label or corresponding touch interaction, and an unobtrusive marker for zero-length output are possibilities, not settled visual designs. Make overlapping areas intelligible without disrupting reading.

**Classification-only layers and commentary**

The same range infrastructure can represent commentary classification, even though classifying something as commentary does not transform its text. The default intended writing/review view is to show all text with commentary ranges distinguished inline. The author should also be able to switch to a prose-only view in which commentary is hidden, not deleted, without changing either the prose or the commentary itself. An unmarked full-text view is also a natural option.

For a classification-only layer the transformation on/off distinction has no literal effect (identity transformation). Separate the choice of showing or hiding its annotations from the choice of including/excluding classified text in a view. The exact mapping of the four-state control to commentary, including whether to offer a separate filtering toggle, remains to be decided. The author can still reclassify or move boundaries as before. Filtering commentary for the manuscript view must not silently alter its content or export it as prose.

**Relationship to revision and other layers**

Share range representation, components and layer-management UI where practicable with the revision-pass system in section 6. Revision coverage marks and commentary labels are not text transformations, but the author's actual edits during a revision or input session are transformations. The session history model below (section 6) extends this mechanism to authored changes, not just AI-proposed cleanup. Potential implementation questions rather than committed requirements:
- Define how multiple overlapping transformations compose and what “original text as seen by this layer” means if another layer changes the same range. Avoid ambiguous ordering, duplicate removals, or reintroducing text by accident when toggling a layer.
- Anchor layers robustly across text insertions, deletions, reordering, and asynchronous recognition/cleanup, including zero-width markers; do not rely on stale character offsets.
- Decide whether layer defaults and per-area overrides are stored at project/document/session level, and distinguish view preferences (e.g. markings visible) from changes to the underlying author-controlled text and transformation decisions.
- Define how manually editing a transformed range, accepting/rejecting proposals, and rerunning a pass affect retained original text, layer state, and review history. Preserve the author's edits and avoid quietly reenabling previously rejected changes.
- Ensure export deliberately selects the intended projection (e.g. cleaned prose, full text with commentary, source transcript, project metadata); visual inspection toggles should not accidentally change the manuscript that is exported.

## 4. Vocabulary and adaptive recognition

A static dictionary of misheard string → desired spelling is insufficient and sometimes harmful. Distinct spoken terms may be recognised as the same common word; globally replacing every appearance can corrupt valid prose.

Desired capabilities:
- Add and edit project-specific names, places, invented terms, specialist terminology and preferred spellings in context.
- Correct a misrecognised word inline naturally, then offer to remember the intended term and its pronunciation/misrecognition if useful.
- Learn from accepted corrections, with author control over what is remembered.
- Extract candidate vocabulary from an existing manuscript or reference material for approval.
- Supply appropriate vocabulary and contextual hints to speech recognition itself, not just the cleanup pass.
- Distinguish personal vocabulary, project terminology, scene/session context and immediately preceding text. Use relevant context instead of indiscriminately sending all previous material.
- Optionally re-transcribe a segment after improving its context; never force global substitutions of ordinary words.
- Keep names with similar pronunciations distinct where possible.

No model fine-tuning is required by the initial design. Contextual hints, selective retrieval and a correction history are prospective approaches. Evaluate impact with the author's actual speech, including false positive insertions.

## 5. Prose versus author commentary

Two normal habits:
- Direct composition, where nearly every spoken word belongs in the draft.
- Mixed composition/ideation, where narration alternates organically with the author's thinking aloud about the book, setting, continuity, future edits, or other matters.

There is only one microphone stream. The application should optionally identify which passages are likely prose and which are commentary without requiring the author to change modes manually every time.

- Classify arbitrary text spans and preserve original ordering and boundaries.
- A classification is metadata, not a rewrite. Both types retain the author's words. Provide a manual/unclassified or uncertain state.
- Author can adjust boundaries, reclassify a selection, remove an incorrect marker and revert decisions.
- Reclassification examples may be fed back into the classifier's future context to adapt to individual dictation habits; not an automatic transfer of all manuscript material to other systems.
- Show commentary inline by default with its classified ranges visibly distinguished; optionally hide it in a prose-only view, display all text without markings, collapse it, or move/link it as an annotation alongside a relevant passage. Use the general non-destructive layer model in section 3 rather than treating commentary as a destructive cleanup operation.
- Export the prose separately from commentary; preserve both in a project export.
- Allow direct-dictation use with classification disabled.
- Optional explicit markers/commands could help (not required to use the mode).

Keep this classification operation logically independent of the clean-up transformations, even when run in the same AI request and represented through the same range-layer infrastructure. It can be rerun without changing the contents of passages. No unsolicited reactions, ideas, analysis or development of the spoken commentary.

## 6. Manuscript navigation, annotations and revision markers

While dictating, the author can navigate to passages for reference, reread, quickly correct, mark or annotate them without disrupting the ongoing draft. Actual simultaneous text editing is a lower priority than lossless continuation and reference navigation.

- Independent reading/editing position and dictation insertion point.
- Highlight or mark “come back to this”.
- Create notes anchored to a passage, or link a note to several locations.
- Relate a newly dictated piece of commentary to the earlier text being referenced.
- Move or reorganise scenes and chapters without losing their annotations and revision history.

### Layered, user-defined editing passes

Revision is not necessarily linear and is not a single bookmark. The author performs multiple passes, each with a particular objective, often jumping around the manuscript. Passes can overlap, occur in different orders, be interrupted and resumed, or apply only to selected passages.

Examples from actual practice:
- **Input verification:** reread newly written material to fix transcription, classification, fictional names and terms, typos, missing and misspelled words; recover what the author intended, not rewrite it. Usually done close to the writing session, sometimes in partial ranges before resuming dictation.
- **Continuity and expansion:** inspect intra-scene clarity, descriptions, staging, how actions are conveyed, and whether scenes and chapters connect; add material, reorder or alter the text manually when appropriate.
- **Style and phrasing:** work on sentences, cadence, concision and stylistic decisions, including jokes, meta humour, callbacks, reader expectations and how humour interacts with the plot.
- **Grammar/proofreading:** a further independent pass.

These are examples, not prescribed mandatory stages. Let the author define the names and objectives of passes and activate the current one. They may later split or combine passes or choose presets.

### Coverage rather than position

- Track review coverage as sets of disjoint document ranges, not “everything before the cursor is done”.
- Allow multiple overlapping coverage layers and a visual overview of each layer. Reuse the general range-layer representation and UI from section 3 where appropriate, without implying that coverage marks change the text.
- Each pass can have a defined scope, possibly much less than the entire manuscript: universal 100% coverage is not always an appropriate goal.
- Manually mark arbitrary selected regions as reviewed, unreviewed or needing another look. Allow edits that affect an earlier review to be flagged as changed since review, rather than automatically erasing the author's past work.
- Track actual text reviewed separately from “needs work” notes and revision tasks.

Revision targets may be text ranges, scenes, chapters, particular occurrences, transitions between adjacent scenes, or relationships among nonadjacent scenes. Example: reviewing the connection/callback between scene 15 and scene 31 says nothing about the intervening transitions. A transition itself may be reviewed without claiming either complete scene has been reviewed.

Potential technical design: stable scene/block identities plus persistent ranges and relationship anchors; review records identify their scope and relevant version(s). Reordering should carry range reviews with the text; a newly formed boundary may need its own review. Changes to reviewed material can be surfaced as staleness, with policy chosen later.

### Edit and input sessions as dynamic transformation layers

Distinguish the **revision coverage** layer (which areas the author has reviewed for a purpose) from the **actual revisions** (which words or structures the author changed while doing so). A passage may be fully reviewed without changing a single word. Conversely, an edit does not establish that the complete surrounding passage has been reviewed. They share the general layer/range mechanism but convey different information.

Extend the non-destructive transformation mechanism to all authored editing sessions and potentially all input sessions, not just AI-assisted transcription cleanup. The manuscript's creation and subsequent revisions can then be inspected using a unified history and editor interface.

**Session, classification and individual change**

- An editing pass type is a reusable named category, such as style, continuity and expansion, input verification, or grammar. An individual editing session is an instance of that type, not the type itself.
- The author may declare an editing purpose before beginning a session, or simply edit without assigning a type. Changes made without a declared purpose should still be recorded, under a general/unclassified edit or input category. The author need not select a mode for every keystroke.
- Dictation has an identifiable input origin. Keyboard input could be fresh composition, correction or revision; distinguish origin (keyboard, dictation, automated cleanup, etc.) from intended purpose (composition, a particular edit pass, unspecified). How much to infer and when to allow manual classification remain open questions. Do not require a model to interpret the author's creative intention.
- Store the edits made during each session as its own dynamic layer, comprising independently bounded insertion, deletion and replacement areas (and potentially structural changes). An insertion is a transformation from an empty input; a deletion transforms to an empty result.
- Multiple sessions of the same category remain separately inspectable. For example, a layer named “Style editing — morning, 21 Dec” might contain all the changes the author made during that particular session, scattered across the manuscript. Retain precise times separately; the history UI can use readable date/time-of-day labels, with more detail when sessions would otherwise be ambiguous.
- Session boundaries and how to group low-level text operations into meaningful change areas are not yet prescribed. Record enough provenance to inspect individual changes rather than requiring a whole-session rollback. A declared pass may span breaks or devices; automatic session grouping versus explicit start/end is a design question.
- Classify input sessions differently from revision sessions where useful, while using the same transformation representation and visualisation. Preserve the distinction between the author's manual work and earlier machine recognition, cleanup or classification.

**Local, in-context history inspection**

- Browse the document's edit sessions: when the author edited, which pass they were doing if declared, and what areas they changed.
- See the affected areas in the current manuscript context, not only a detached whole-document before/after diff. Toggle session layers or individual areas between before/after states and show or hide their markings using the layer UI in section 3.
- Compare the historical input and result of a particular change, even when it affected a very small range or several separate regions in a session.
- Inspect several layers affecting the same area and navigate their chronological/causal relationship. Edits should stay associated with the relevant text as it moves; deleted areas still need inspectable anchors.
- A historical layer can be previewed without modifying the current authoritative manuscript. Where subsequent edits overlap or depend on an earlier one, an in-context preview is not necessarily the same as displaying an exact historical document revision; distinguish these cases and surface ambiguity rather than pretending all layers are independent.

**Granular reversion as a new edit, not history deletion**

The author should be able to restore an individual earlier change area to its pre-application text, rather than having to roll the entire document or session back. The restored content becomes part of the current manuscript through a new transformation in the inverse direction (a compensating edit). For example, if an earlier edit replaced one phrase with another, a later revert may replace that phrase with its original wording; reverting a deletion may insert the earlier words again.

- Record a revert in its own place in the cumulative edit history (and in the current edit session, if appropriate). Keep the original change; do not erase, overwrite or merely deactivate its historical record.
- Give the new operation an explicit revert reference to the exact earlier affected area/operation, its parent session/layer, and the relevant historical version or stack of modifications. The history should show that the restoration was a revert of a particular edit, not an unrelated coincidence of wording.
- Reverts themselves are ordinary recorded changes and can be inspected or reverted later. Multiple reverts of different areas remain linked through the evolving history.
- Include stable IDs and causal document revision context for every operation, not solely a wall-clock timestamp. Record the document revision(s) on which the change was based/applied, and identify its resulting revision. This also applies to new input, cleanup, classification and revision annotations as appropriate. Keep wall-clock times for human-readable history.
- Think of a logical/vector-clock-like relationship between modifications and their dependencies rather than deriving causality from clock times, especially if the phone is dictating while the computer edits the same document. The exact representation (e.g. server-ordered revision numbers and parent IDs, a revision DAG, or vector clocks if needed for distributed concurrency) remains to be chosen.

Potential implementation questions rather than final decisions:
- A historical preview that toggles a layer or area is a different operation from an explicit, persistent revert. Define the author-facing distinction so exploratory comparisons cannot inadvertently change the draft.
- A direct inverse is straightforward only if the affected range has not subsequently changed; later edits may replace, move, or depend on the earlier result. Determine how to apply an inverse to the present document while respecting the author's later changes. Where no unambiguous mapping exists, show the competing texts and let the author decide; never silently overwrite intervening work.
- Keep durable range provenance and enough historical input/output data to reconstruct precise local changes. A compact operation history, stable anchors and snapshots/checkpoints are possibilities; no particular storage format or concurrency algorithm is selected.
- Avoid confusing the editing-purpose category, an individual history session, specific change operations and coverage status; they are distinct entities even if the UI shares layer management and range visualisation.

## 7. Semantic retrieval as a mechanical editing tool

Search should go beyond exact matches when explicitly requested. The author makes the creative decisions; the application finds potentially relevant evidence.

Examples:
- Find occurrences of a character's name, aliases and indirect references.
- Find passages in which that character speaks, including dialogue attribution.
- Find references to a particular event, object, place or earlier scene.
- When changing a character's name, find possible rhymes, puns, phonetic jokes, or other references that may cease to work.
- Locate comparable transitions, repeated motifs or relevant callbacks on request, without evaluating their literary merit.

Results should be passages with navigable source locations, direct versus inferred match types, and visible uncertainty. Never claim exhaustive recall where not warranted. The author reviews and changes each relevant passage themselves. Potential future integration: search results can be pinned to a revision pass as a checklist of candidate occurrences.

Possible implementations: literal search, spelling/phonetic matching, semantic embeddings, entity/reference indexing, and query-specific classification. No automatic editorial reports or creative commentary.

## 8. Reliability, usability and data model

Reliability is foundational, not an optional feature.

- Automatically preserve audio while recording, ideally in recoverable chunks with local persistence; no explicit save step should be needed to avoid losing a session.
- Recover from unexpected power loss, app termination, tab closure, navigation, connectivity loss and failed processing with minimal loss.
- Asynchronous jobs must be retryable without duplicating passages or overwriting author edits.
- Autosave document changes; show clear uncertainty about sync/processing failures. Distinguish audio safely captured from audio uploaded and processed.
- Mobile-first, spacious, readable editor; consistent typography and stable reading/cursor positions. Avoid fixed tiny text boxes or huge distracting recording animations.
- Useful information available while speaking: current text, notes, earlier passages, progress and lag. No decorative visualization that monopolises the available screen.
- Correct structural paragraph representation; manual formatting and automatic formatting should be consistent.
- Export actual manuscript text easily (at least plain text; Markdown/other formats are prospective), optionally export commentary, annotations, revision metadata and source audio for recoverability. Avoid lock-in.

Conceptual layers: input/audio history, recognised text history, non-destructive cleanup transformations and their source/result spans, author input/edit session transformations and linked revert history, current author-edited document, prose/commentary metadata and view filtering, annotations and relationships, revision coverage, semantic index. Store layer effect decisions and display/inspection preferences distinctly where appropriate. Independent where practicable; derivative indices must be rebuildable. The authored manuscript should survive if AI services or metadata are unavailable.

## 9. Technical investigation and open decisions

Ideas from earlier discussion, not chosen dependencies:

- Compare streaming and final recognition providers independently, including local models, swapping provider/model without rewriting the editor. Look for partial/final tokens, endpoint detection, contextual hints and per-segment correction facilities.
- Evaluate raw transcription, final transcription, cleanup fidelity, context sensitivity and omissions separately. Use a small common corpus of ordinary prose, dialogue, invented vocabulary, technical speech, and long passages with pauses. Record each once for fair comparison where audio upload is supported. Measure manual correction effort and recoverability in addition to word error rate.
- Explore robust recording and progressive processing before committing to a full editor feature set. A simple initial prototype could include a persistent recorder, shared document, provider selection, conservative cleanup and export.
- Decide later on authentication, sync/backend, document model, local/offline capabilities, conflict handling, storage policy, pricing, model/providers and production deployment.
- Test long recording and recovery under real device conditions, including Android background restrictions and browser tab changes.
- Test dual-device concurrent input and delayed asynchronous edits specifically; a plain “last write wins” document synchronisation scheme is unsuitable if it can lose work.

## 10. Working priorities

The eventual application may become a broad authoring instrument; the wishlist is not an MVP commitment. Current evidence most strongly supports:
1. Faithful, high-quality recognition and controllable cleanup.
2. Durable capture, recovery and autosave.
3. An effective, readable cross-platform editor, including live phone/desktop use.
4. Progressive processing, contextual vocabulary and non-destructive inspectable cleanup layers.
5. Prose/commentary classification and author-controlled annotation.
6. Layered revision coverage, input/edit-session history with granular reversion, relationships and on-demand semantic search.

Preserve the creative boundary throughout, regardless of how much functionality is eventually added.
