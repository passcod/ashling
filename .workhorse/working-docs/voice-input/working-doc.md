---
status: draft
---

# Voice input

Finding out which speech recognition to use, and what may tidy its output, before designing voice input itself.
The aims come from the [design notes](../../../docs/design-notes.md): the recording is kept whatever happens to the processing, the raw transcript is kept, and tidying is separate layers that only take away or mark, with nothing written by AI.

## Findings so far

### Recognition: ElevenLabs

From three synthetic clips (one clean New Zealand voice, 20 to 30 seconds each), of which two could be transcribed before the key's credit limit was reached.
Synthetic speech is far easier than a person at an ordinary microphone, so this says what the service can do, not how accurate it will be.

- Scribe v3, given the whole recording, kept every "um", "uh", repeated word and false start. It answered in under a second.
- Invented names came out wrong without help: "Tamsyn Orrowe" as "Tamsin Oro", "Kethrin's" as "Catherine's", "Aelwyn" as "Eilwen". Given the names as hints, all were right. The hints are where the author's vocabulary would go.
- Each word comes with its times and a probability. Wrong names had some of the lowest probabilities (0.39 for "Oro", 0.78 for "Eilwen"), but "Tamsin" got 0.99, so a low probability is a useful sign and a high one proves nothing.
- Spoken punctuation is written out as words ("full stop", "new paragraph", "open quote"), sometimes with the real punctuation as well: `Open quote, "Come in," comma, close quote`. Turning it into punctuation is ours to do.
- It punctuates and adds quotation marks to dialogue by itself. That is the recogniser's reading and not the author's words.

Its own option for leaving out fillers and false starts isn't suitable as it stands.
It removed the fillers and repeats, but also changed `"I... I don't know," she said` to `"I don't know,"`: a hesitation the character was meant to have.
It returns only the tidied text, so nothing shows what went or how sure it was.
It left "were lit. No, wait. The Vashti lanterns were dark", which is a real correction by the author.

Not tried: live recognition (Scribe v3 Live). It works over a WebSocket, which the development environment's network doesn't allow, so it can only be tried from the deployed server.
Live sessions can be resumed within 10 minutes of a dropped connection, and vocabulary can be changed during one.

ElevenLabs keeps what it is sent by default, and only enterprise customers can turn that off.
A transcript can be deleted through its API, which doesn't say what happens to the audio.

### The author's recording

Twelve minutes at an ordinary microphone: a scene of 890 words read out, with 640 more words of asides, corrections and instructions added while reading, as when writing.
The recording and its text aren't kept in this repository.

- With names as hints, Scribe v3 misheard nine places in the 890 words, or 1%, besides spelling and numerals. The author checked against the recording.
- Without hints, a place was wrong every time and two people's names were wrong once each. With hints every name was right, including the one the author spelt out letter by letter.
- The probabilities did not find most mistakes: "fine" for "foreign" had 0.95, and "it" for "he'd" had 1.00. Of 21 words under 0.8, most were right.
- Comparing two recognisers did find some: Scribe v2 made more mistakes overall, but had "foreign", "he'd", "instant" and "more" right where v3 didn't. Where they disagree is worth showing to the author, though three of the nine were misheard the same way by both.
- Spelling is American ("recognize", "center"). Giving the New Zealand spellings as hints made no difference, so this needs a step of ours, from a word list and without AI.
- Numbers are written as numerals ("50") unless asked for as words, which worked.
- There were 43 "um" and "uh", 11 words said twice in a row, and 31 pauses of a second and a half or more. The longest was 4.6 seconds. Many of the pauses fell in the middle of a sentence, so a pause can't end anything.
- Its option for leaving out fillers again changed the author's words: a question in dialogue became a statement, a "No, no" lost a "no", and an "its" became "his".
- Twelve minutes were transcribed in 5 to 8 seconds, for about 5 US cents.

### Kinds of speech that aren't the text

Prose and commentary aren't enough. The recording had:

| Kind | For example | What should become of it |
| --- | --- | --- |
| Stumble | "um", a word started again | Left out |
| Retake | The same phrase said again | Only one kept |
| Correction | "cleaned. Or clean" | The later wording kept |
| Spelling | A name, then its letters | Left out, and the name added to the vocabulary |
| Instruction | "let's parenthesise that clause", "we'll trail off here, ellipsis" | Kept and marked, for the author to act on while editing |
| Marker | "back to dialogue", "this is" and a character's name | Kept and marked; may settle what follows |
| Note | Thoughts about the story, from one sentence to two minutes | Kept, apart from the text |

Notes hold most of the fillers, where they matter least.

### Tidying by rule

Tried on the transcript of the recording, plus one synthetic clip for more repeats.

- "Um" and "uh" need nothing more than a word list.
- "Like" was a filler wherever the recogniser put a comma after it, and not elsewhere, in all 18 clear cases. That is one speaker and one recording.
- A word said twice in a row is not enough by itself: four of the twelve repeats within a sentence were meant, three in dialogue and one for emphasis. This is where a decision model could help.
- No rule tells the other kinds of speech apart, which is the larger use for a decision model.

### Recognition: others

From each company's own documentation and price list; none tried.
Prices are US dollars per hour of audio, paid as used.

| Provider | Live | Whole recording | Keeps fillers and false starts |
| --- | --- | --- | --- |
| ElevenLabs Scribe v3 | 0.22 | 0.20, plus 0.05 with vocabulary | Yes, seen |
| AssemblyAI 3.7 | 0.30 or 0.45 | 0.21 | Fillers, repeats, stutters and false starts, for whole recordings |
| Deepgram Nova-3 | 0.29 | 0.26 | A fixed list of fillers, when asked |
| Speechmatics | Not checked | Not checked | Marks each filler as one, which would suit a layer |
| Soniox | 0.12 | 0.10 | Not checked |

At these prices the cost hardly separates them.
AssemblyAI uses some customers' files for training unless they opt out.

### Tidying: Copilot decision models

They answer yes or no, pick one of several options, or rate on a scale, each with a probability, about one piece of text.
They can't write text, which suits the rule that AI doesn't write here, and the probability is what allows leaving things alone when unsure.

- Tried on the author's computer, with their own Copilot sign-in. Two models were offered: GPT-6 Luna Decisions, the default, and Microsoft-Decision-1.1. Both take 32 questions and 256 KiB a request, and answered in about 0.4 seconds.
- The token can be a fine-grained personal access token owned by a personal account, with the "Copilot Requests" permission.
- The only documented way in is GitHub's SDK, which exists for Rust and runs a copy of the Copilot runtime. The part needed here is two files, 180 MB, and takes about 15 MB of memory of its own while it runs, besides what it maps from those files. The server starts it for each transcript.
- The SDK marks them as experimental.
- Using one person's Copilot for other people's documents may not be allowed; the terms haven't been read.

The transcript of the author's recording was split into 105 sentences, 37 of them not story, and each was sorted into the kinds above, with the sentences around it in view.

| | Luna | Microsoft |
| --- | --- | --- |
| Right kind | 99 | 96 |
| Story mistaken for something else, of 68 | 0 | 6 |
| Something else mistaken for story, of 37 | 4 | 2 |
| Wrong among answers with a confidence of 0.7 or more | 0 of 87 | 1 of 84 |

- Luna fails in the safer direction: what it misses is a note left in the text, not story taken for a note.
- Its four misses were all short or unsure (confidence under 0.6), and each lay between two notes. Asking about runs of sentences, or letting unsure ones follow their neighbours, may catch them.
- Three sentences held an aside inside the story. Sorting whole sentences can't separate those.
- For "like", both were worse than the comma rule: Luna called every one a filler, including "just like it", at 0.98.
- For repeats, Luna got 10 of 13 and Microsoft 11, where calling every one a stumble gets 8. Luna was sure, and wrong, about "No, no" and "I, I" in dialogue. Neither is good enough to remove a repeat unseen.

This is one recording by one author, and the kinds were thought up from the same recording, so another recording is needed before trusting the numbers.

## Approach being considered

1. Recognise the whole recording verbatim, with vocabulary.
2. Find candidates by rule, without AI: "um" and "uh", a word or phrase said twice, spoken punctuation, long pauses.
3. Ask a decision model which sentences are notes, instructions and markers, and mark those in a classification layer.
4. Make each kind a layer of its own. Repeats inside dialogue are left alone.

The rules and the marks are separate, which also gives a mode with no AI after recognition.

## Text while speaking

What the [design notes](../../../docs/design-notes.md) ask for: provisional text while speaking, settled passages at natural breaks, the original sound of each transcribed again by the more accurate model, and tidying and sorting as each is done, with speaking never waiting for any of it.

1. The sound is recorded as before, on its own. Whatever happens to the rest, the recording is whole.
2. While recording, the sound also goes through the server to live recognition. What it hears is shown at the place where the text will go, in a lighter style. It isn't in the document: it can't be edited, isn't saved, and is only there to be glanced at.
3. The editor listens for pauses. A passage ends at a pause where the live text has come to the end of a sentence, so that a pause for thought in the middle of one doesn't cut it. How long the pause has to be depends on how long the passage already is, starting from about a second and 15 seconds of passage.
4. Each passage is transcribed by Scribe v3, as whole recordings were, and that replaces its live text and goes in the document. So everything in the document is of the same quality with or without live text, and losing live recognition loses only the preview.
5. Fillers are left out and asides marked for each passage as it goes in.

All of a recording's passages go in one "Transcript" layer and one "Fillers" layer. Otherwise a long session would leave dozens. That needs the core to add to a layer that has others above it, which is safe for new text and for leaving out words from it, since nothing above can depend on them.

Live text can't replace the second transcription yet, since nobody has compared their accuracy. Doing both costs about 0.45 US dollars an hour.

Left for later: speaking into the phone while writing on the computer. Only one place can write in a document at a time, so for now passages stay with the recording while another device has the document.

## Recognition on the author's own device

This began as an experiment, for finding out whether a model that runs in the browser is good enough, with Qwen3-ASR in two sizes, Odesa 1 Mini, and Cohere Transcribe 2 (Apache 2.0), and Parakeet TDT 0.6B v3 by NVIDIA (CC BY 4.0), all open.
It is: Parakeet for the preview, Cohere for the text and Gemma for the rest are what is used [by default](../../specs/voice/dictation.md#what-is-used-by-default), and the Qwens and Odesa are gone.
On the author's desktop, the preview is instant and nearly complete, and the text follows a couple of seconds after stopping.

| Model | To download | Word errors on 73 clips of LibriSpeech, in Chrome, as published |
| --- | --- | --- |
| Qwen3-ASR 0.6B | 0.7 GB | 4.2% |
| Qwen3-ASR 1.7B | 1.5 GB | 3.3% |
| Cohere Transcribe 2 | 1.5 GB | 2.6% |
| Parakeet TDT 0.6B v3 | 0.5 GB | 3.2% |

- These models can't stream. For the preview, the latest sound is gone over again every few seconds, back to the last pause or for as long as is chosen, and the oldest of it is settled when it gets too long.
- They end whatever they hear in a full stop, so the preview can't say whether a sentence has ended. Passages then end at pauses twice as long.
- They give no times or probabilities for words.
- Cohere's can be asked to leave in fillers and repeats, and is. It can't be told which names to expect.
- Parakeet is there for lighter use, and for the preview while Cohere's does the text. It can't be told names either. It hasn't been tried on the author's recording.
- Other open models lead the rankings, but none can be had for a browser. Odesa 1 Mini is a Qwen3-ASR 1.7B trained further, so its weights can go in the browser build of that one: the result is published as a [release](https://github.com/passcod/ashling/releases/tag/odesa-1-mini-onnx-1). Ishiki's are 13 and 34 billion parameters.

On the author's recording, compared with ElevenLabs once fillers are left out of both:

| Model | Words that differ | Fillers kept, of 44 | Quotation marks, of 54 | Time, on an Intel Arc B580 |
| --- | --- | --- | --- | --- |
| Qwen3-ASR 0.6B | 11.5% | 16 | 2 | 67 s |
| Qwen3-ASR 1.7B | 7.7% | 0 | 3 | 73 s, in another run |
| Qwen3-ASR 1.7B, told seven names | 6.6% | 0 | 0 | 73 s |
| Odesa 1 Mini, told the same names | 7.4% | 0 | 0 | 80 s |
| Cohere Transcribe 2 | 3.3% | 44 | 0 | 83 s |

- Cohere's is good enough for the text. What it gets wrong is mostly names, and it writes no quotation marks. It also kept up as a preview, on a paragraph read aloud with every figure right.
- Qwen's isn't good enough for the text, but may be for the preview. The larger one gave plausible wrong words, such as "sortilege" for "subterfuge".
- Odesa's is no better than the Qwen it was made from, for this voice.
- Given nothing but quiet, Qwen's and Odesa's repeat the names they were told to expect, all of them and in order. Cutting a long recording where it's quietest can leave such a piece at its end. So pieces without speech are skipped, the quiet around speech is left out, and a list that comes back anyway is taken out.
- Taking noise out of the sound first isn't worth trying: [a study of four current models](https://arxiv.org/abs/2512.17562) found that it made all of them worse, in noise and without.
- Naming seven names helped the larger Qwen with some of them (Gaoling, Ba Sing Se, Li and most of Meng), but not every time.
- ElevenLabs isn't always right either: without being told, it wrote "Garding" for Gaoling.
- They need a browser with a graphics processor it can use for this, with 16-bit floats.

A second model can tidy what the first heard: Gemma 4 E2B (Apache 2.0, 3.1 GB to download, half of it a table that stays on the disk).
It never writes freely.
For each piece of the text it gets to pick between the changes that are allowed there, by how likely it finds them, so that a word that isn't one of the names to expect can't change.
That keeps to what the [design notes](../../../docs/design-notes.md) say of nothing being written by AI.

Left to write freely, on made-up passages with the faults that Cohere's transcripts have:

- Qwen3 1.7B and Qwen3.5 0.8B missed most quotation marks, and Qwen3.5 2B rewrote passages.
- Qwen3.5 4B put none in a whole dialogue, and changed names for others.
- Gemma 4 E2B found nearly all, but reworded some sentences.

Held to the allowed changes, on 13 passages that its settings were also chosen on, Gemma put in 48 of 53 quotation marks and 4 that don't belong, corrected 20 of 24 names, and took nothing for a name that wasn't one.
It takes a thought for speech at times, and misses replies that nobody is said to say.
It corrects names that sound close (Kiyoshi, Basingse, Maine for Meng, Lee for Li), and leaves those that are far off or that are words in small letters (gardening for Gaoling).
On the author's recording it did less well: 29 of 47 quotation marks that ElevenLabs has too, and 22 that it doesn't.
Many of those close and open again between two sentences of one speech, and others are around the author's remarks.
It corrected Kyoshi, Li and Meng, and changed no other word.
More of a push towards names corrects no more of them, and makes names of ordinary words.

#### Sorting in the browser

For no text to leave the device either, a model there would also have to do what [Copilot's decision models](#tidying-copilot-decision-models) do.
Tried on 86 made-up sentences, 38 of them not story, with the weights as published:

| | In the right layer | Story taken for something else, of 48 | Something else taken for story, of 38 |
| --- | --- | --- | --- |
| Gemma 4 E2B, only told the kinds | 35 | 24 | 11 |
| Gemma 4 E2B, shown examples | 67 | 1 | 14 |
| Strands Decider v2 E2B | 71 | 1 | 12 |

- Strands Decider is a decision model made of the same Gemma (Apache 2.0). It reads the text in both directions, which the browser build of Gemma doesn't: without that, it took 8 sentences of story for something else.
- Both fail in the safer direction. Most of what they miss are questions and asides about the story that could be narration, and wording said again.
- Luna hasn't been tried on these sentences, so the numbers can't be compared with its.
- It is done now, with plain Gemma. The question repeats the sentence, and a note is taken to be a little likelier right after another.
- The 4-bit weights that the browser runs are less sure than the published ones, which those numbers are for. With 37 more sentences, and the same question and examples, 99 of 123 went in the right layer with the published weights, and 86 with the 4-bit ones.
- With more examples and settings chosen for the 4-bit weights, that is 92. It takes 2 of 75 sentences of story for something else, and misses 17 of 48. Settings chosen without the dictation they're tried on also give 92, but take 4 for something else.
- Anything tried here from now on should be tried with the weights that the browser runs.

#### Asking, proposing and judging

For what needs the context to put right, such as two words heard as one: a decision model is asked whether a sentence was misheard, a language model proposes what was said, and the decision model picks between that and what was heard.
Tried on 20 made-up sentences, 12 of them misheard:

- Asking works. The Decider found all 12, and took 1 of the 8 others for misheard.
- Proposing doesn't, with Gemma 4 E2B: what was said was among its proposals for 3 of the 12. It mostly gave back what was heard.
- Judging can't make up for that. It preferred a wrong proposal to what was heard ("a plea to the bishop" for "appeal to the bishop"), so it needs a way to turn all of them down.
- Another recogniser could be what proposes, having heard the sound. Of the 43 places where Cohere's transcript of the author's recording differs from ElevenLabs, one of the Qwens agrees with ElevenLabs in 19.

#### Reworking unplanned speech

Reading out a draft and thinking aloud need different things: the first has to stay as it was said, and the second is too raw that way.
So Gemma can also write what was said as it would have been typed, in a layer of its own, when the author asks for it.
Unlike the tidying it writes freely, and is only checked afterwards: a part with too many new words, or too few left, stays as it was.
That bends the rule that nothing is written by AI, so it's off until chosen, and would have to go in a mode without generative AI.

Tried on nine made-up rambles of about 100 words:

- Paragraphs came where the subject changed, false starts went, and misheard words that made no sense there were put right (brake for break, son for sun).
- Writing that was already finished stayed exactly as it was.
- It got a self-correction wrong once, making "third time this month. Second time. No, third" into "the third time this month, the second time", and twice made a doubt into a statement or dropped a short remark.
- The example it's shown matters: a second one stopped it from taking out "like" where the author talked about the word.

It hasn't been tried on real speech, or for how long it takes on a graphics processor.

#### Local by default

Where this should go, if it becomes more than an experiment:

- What the browser can recognise and tidy itself, it does, without the author choosing models.
- Where it can't, nothing is sent to another company unless the author agreed to that. Without it, the recording is still made and kept, and can be transcribed on another of their devices that can, as recordings are in their account.
- Names to expect may only be for the tidying, for every recogniser, as Cohere's can't be told them. For now that is a choice, to see what ElevenLabs loses by it.
- On a powerful phone, Parakeet and Cohere work well without Gemma.
- On the author's phone, a Galaxy S21, the tab crashed after the first few words with Cohere's, which did run there in a native app. Two models at once need the memory of both.

If they are good enough, but too slow or too large for a browser:

- A small program on the author's computer could run them, and offer them to the editor at a local address once the two are paired.
- Ashling's own server could run larger ones on rented graphics processors, as a setting. It keeps the recordings already, so that trusts nobody new, unlike ElevenLabs. Not for the experiment.

## What is built

Recording in a document, keeping recordings in the account, transcribing the whole recording, and putting the transcript in where the cursor was, with fillers left out in a layer and notes, instructions and retakes marked in others: see the [dictation spec](../../specs/voice/dictation.md).

[Text while speaking](#text-while-speaking), as described above, for authors who turn it on. Live recognition itself has only been tried against a stand-in, as it can't be reached from where this is developed.

Still to come:

- Marking for anyone but the author, which needs Q4 settled.
- New Zealand spelling, "like" and stumbles, as layers of their own.
- Trying [text while speaking](#text-while-speaking) with a real voice: how good the live text is, and whether passages end in the right places.
- Speaking into one device while writing on another.

## Open questions

- [x] **Q1. The author's recording.** How do the options do on a real reading at an ordinary microphone? Scribe v3 does well enough to build on, see [above](#the-authors-recording). A better microphone and the other providers are still to be compared.
- [ ] **Q2. Which other providers to try.** Each needs its own account and key. AssemblyAI and Speechmatics look the most different from ElevenLabs in ways that matter here.
- [ ] **Q3. Retention.** Is it acceptable that ElevenLabs keeps recordings and transcripts? [privacy.md](../../../privacy.md) has to name every company that receives audio or text before the app sends it any.
- [ ] **Q4. Decision models for other people.** May the server use one person's Copilot for everyone's documents, or would each author connect their own? For the trial, only the author's own account uses it. The trial's token was made to expire after 90 days, around the end of March 2027, as a reminder to settle on a better set-up by then.
- [x] **Q5. Instructions.** Should spoken instructions be carried out, or only marked for the author to act on? Only marked: they are the author's instructions to themselves for when they edit.
- [x] **Q6. Notes.** Where do spoken notes go: a classification layer over text that stays in place, or somewhere beside the text? In the document, as layers like everything else, until use shows otherwise. The [design notes](../../../docs/design-notes.md) settle how they are read: shown and marked by default, with a view of the story alone in which they are hidden and not deleted. Exporting without them is the author's choice at the time, and never a side effect of hiding them: see [hiding classified text](../../specs/layers/states.md#hiding-classified-text).
- [x] **Q7. Where recordings belong.** Should they stay in the browser that made them, or be kept in the account too? In the account too, stored with the documents.
