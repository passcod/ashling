---
id: DIC
---

# Dictation

Applies to recording the author's voice in a document, turning a recording into text, and putting that text in the document.

## Recording

The author MUST be able to record their voice while a document is open, and to keep writing in it meanwhile, whether or not they are signed in or have a connection.
The editor MUST save a recording as it is made, so that closing the editor or losing power loses no more than its last few seconds.
Where part of a recording can't be saved, the editor MUST tell the author, and MUST keep trying to save it.
Recording MUST go on until the author stops it or leaves it, however long they are silent.
Where recording ends for any other reason, the editor MUST tell the author.
The editor MUST show that it is recording for as long as it is.
The editor SHOULD ask the browser not to filter noise or echoes out of a recording.

## Recordings

A recording MUST be kept until the author deletes it, whatever happens to its transcription.
The editor MUST list a document's recordings with the document, the latest first, and the author MUST be able to play, save to a file and delete each.
Recordings whose document is gone, or that never had one, MUST be listed with every document.
The author MUST be able to add a recording to a document from an audio file.

## Recordings in an account

While the author is signed in, every finished recording in the browser that isn't in another account MUST be uploaded to their [account](../server/accounts.md), with what is known of it and its transcript.
Uploading MUST NOT delay recording, transcribing or the syncing of documents, and MUST be tried again until it succeeds.
The editor MUST show which recordings aren't uploaded yet, and that they stay in the browser while signed out.

Every recording in the account MUST be listed on each device that is signed in, no later than when it next connects.
Its sound need only be fetched when the author asks for something that needs it.
Where a recording's details were changed in two places, the last to be uploaded is kept.

Deleting a recording MUST delete it from the account and from every device, sound and transcript included, and it MUST NOT come back from a device that still had it.
A recording missing from the account without having been deleted MUST be uploaded again from any device that has it.
Recordings are not [backed up](../server/upkeep.md#backups), since a recording's sound never changes.

A recording is kept under `recordings/<account>/<recording>/`, as `sound`, the audio file as the browser made it or the author gave it, and `about`, a JSON object with these fields.

| field | holds |
| --- | --- |
| `name` | the name of the file it came from, or an empty string |
| `at` | when it was made or added, in milliseconds since the Unix epoch |
| `type` | the media type of the sound |
| `length` | how long it is in milliseconds; left out when not known |
| `document` | the document it belongs to; left out when it has none |
| `transcript` | what was heard in it; left out until it is transcribed |
| `through` | how much of it `transcript` covers, in milliseconds; left out when that is all of it |
| `put` | how many characters of `transcript` were put in the document, where not all were; left out otherwise |
| `marks` | the [sentences that aren't the text](#what-isnt-the-text), as an array of objects with `from` and `to`, counted in characters of the transcript, and `kind`; left out until it is sorted |
| `placed` | `true` once its transcript was put in the document; left out otherwise |

In place of a deleted recording there is only an empty object named `removed`.

## Writing while recording

Where the author is signed in and has chosen it, the editor MUST write what they say while they are still recording.
The editor MUST ask them before first doing so, saying whether the sound is sent to another company as they speak, MUST remember their answer, and MUST let them change it.
Where they agreed to it being [recognised in the browser](#recognition-in-the-browser), the editor MUST ask again before first sending any of it to another company.

Unless the author chose to do without, what is heard MUST be shown within a few seconds at the place where the text will go, set apart from the text of the document.
It is a preview, which can be wrong or missing: it MUST NOT be part of the document.

The recording is split into passages.
A passage SHOULD end at a pause between sentences, and the pause needed SHOULD be shorter the longer the passage is.
Each passage MUST be [transcribed](#transcription) on its own once it ends, and the transcript MUST go [in the document](#putting-a-transcript-in-the-document) in place of its preview, which MUST stay in sight until then, also once recording has stopped.
What is left when recording stops is the last passage.
No part of a recording MUST be missing from the passages, or in two of them.

Recording MUST NOT wait for any of this, or fail with it.
Where the preview is lost, the editor MUST try to get it back, and passages MUST still be put in.
Where a passage can't be transcribed or put in, the editor MUST tell the author, those after it MUST wait for it, and it MUST be tried again when the next one ends and when recording stops.
If it still can't be then, the author MUST be able to ask for the rest later, without what is already in the document being put in again.

## Transcription

A recording MUST be sent to be transcribed only when the author asks for that recording, which they MUST be able to do as they stop it, or has chosen to have it [written while recording](#writing-while-recording).
The server MUST refuse to transcribe for anyone who isn't signed in.
Being asked to transcribe a recording MUST NOT by itself make the server keep it or its transcript.
The server MUST NOT write the contents of either to its logs.
The credentials for a speech recognition service MUST NOT be given to browsers.
Transcripts MUST be asked for as spoken, with nothing left out or rewritten, where what recognises them can be asked that.

The author MUST be able to give names and unusual words for the recognition to expect.
These MUST only be used as hints: the editor MUST NOT replace anything in a transcript with them.

Where a recording can't be transcribed, the editor MUST say why, and the author MUST be able to try again.

## Recognition in the browser

The author MAY choose what recognises speech, separately for the preview and for the text: the service that the server uses, or one of the models that the server has for running in the browser.
For each, and for [tidying](#tidying-with-a-model), [reworking](#reworking-with-a-model) and [sorting](#what-isnt-the-text), the editor MUST choose [by itself](#what-is-used-by-default) until they do, and MUST show what it chose.
The choices are kept in the browser, as they depend on what the device can do, and are made with the account's settings rather than in a document.

A model MUST only be offered in a browser that can run it.
While a model recognises the text, a recording's sound MUST NOT be sent anywhere to be transcribed; while one makes the preview, the sound MUST NOT be sent anywhere for that.
The author MAY choose for what recognises speech not to be told the names to expect, which then are only for [tidying](#tidying-with-a-model) and [reworking](#reworking-with-a-model).
Where a model can't be told which names to expect, the editor MUST say so.
Nothing MUST be put down as said where a recording is quiet.
Where a model fails and nothing takes its place, the editor MUST say why it failed.
Recognising a preview MUST NOT hold up the transcription of a passage by more than the step it is on.

A model MUST be downloaded only from the server, and only once the author agreed to it, having been told how much there is to download.
The editor MUST show how far a download is, MUST go on from where one broke off, and MUST let the author delete what was downloaded.
A model that was downloaded MUST work without a connection.

While a model transcribes a recording, the editor MUST show how much of the recording is done, and SHOULD say how long the rest is likely to take.

Models are kept at `models/<name>/<version>/<file>`, and the operator adds them with a command on the server.
The server MUST offer a model only when it has all its files, and only to those signed in.
The licence of a model MUST be kept and given out with it.

The author MAY try a choice on a recording, and see what it hears and how long that takes, without changing the document or the recording.

## What is used by default

There is a large and a small model for recognising speech, and one for everything that is done to the text after that.
Until the author chooses otherwise, the editor MUST use the first of these that the device can run and the server has the models for:

| | preview | text | tidying, reworking and sorting |
| --- | --- | --- | --- |
| everything | small model | large model | the model for that |
| without changing the text | small model | large model | nothing |
| light | small model | small model | nothing |
| services | service | service | the service sorts, and nothing tidies or reworks |

A phone or tablet SHOULD start without changing the text.
Where a model turns out to be more than the device can take, because it can't be loaded, fails at its work, or made the browser close the page, the editor MUST go on with the next of these, and remember it.
The editor MUST show that it did and why, and MUST let the author have everything tried again.
A model that couldn't be downloaded for now is no reason to.

The sound MUST NOT be sent to the service because a model failed, unless the author agreed to sound being sent, or then asks for that recording to be transcribed.

## Tidying with a model

The author MAY choose a model that runs in the browser to tidy what was recognised, whatever recognised it, or nothing.
What is said of [models in the browser](#recognition-in-the-browser) applies to these too, and the text MUST NOT be sent anywhere to be tidied.

It is for what a model that recognises speech can't be relied on for:

- quotation marks around what characters say
- the names to expect, where something that sounds like one was heard instead
- sentences cut in two, or run together

The model only chooses between changes that are allowed at each place, so that nothing in the text is ever written by it.
These are the only ones:

- putting in a quotation mark at the start or the end of a word, with each that opens being closed
- putting in, leaving out or changing a comma or the mark that ends a sentence, between words; a question or exclamation mark that was heard MUST stay
- giving the next word a capital, or taking it away, where the mark before it changed
- writing one of the names to expect in place of words that sound like it and aren't spelt out, which words without a capital have to do more closely, unless they are only everyday words

A name MUST NOT take the place of a word next to one that sounds like it.
Every other word MUST stay as it was recognised.

The changes MUST go in a transformation layer named "Tidied", above the one that leaves out [fillers](#fillers), and MUST be missing when there are none.
The transcript goes in once it's tidied, and the editor MUST show how far that is.
Where a transcript can't be tidied, or the model is still being downloaded, it MUST go in without, and the editor MUST say so.

## Reworking with a model

An author who speaks without a draft says it less well than they would type it.
They MAY choose a model that runs in the browser to write what they said as they would have typed it, or nothing.
What is said of [models in the browser](#recognition-in-the-browser) applies to these too, and the text MUST NOT be sent anywhere to be reworked.
The editor MUST say that this is generative AI where it's chosen, and when it asks whether to [write while recording](#writing-while-recording).

It is for putting in punctuation and paragraphs, leaving out false starts and what the author took back, and writing the word that was meant where another was heard.
It is not for adding to what the author said, summing it up, or carrying out what they say.
Where too many of the words in a part of it are new, too few are left, or it doesn't come to an end, that part MUST stay as it was, and the editor MUST say so.

The author MAY rework a recording's transcript once all of it is in the text, or have that done with every recording, which it is until they choose otherwise.
What is reworked is the text as it was tidied, where the transcript is.
Where the author changed any of that, it MUST NOT be reworked, and the editor MUST say so.
So too where it changes while the model works.

The changes MUST go in a transformation layer named "Reworked", on top of the stack, and changes with no word between them MUST make one.

## Putting a transcript in the document

A recording made in a document belongs to it, and its transcript MUST go in that document.
It MUST go where the cursor was when recording started, however the text around that place has changed since, and the editor MUST show that place until then.
Transcripts of recordings made one after another at the same place MUST be put in in the order they were recorded.
A recording transcribed later MUST have its transcript put in where the cursor is when the author asks.
If the author hasn't placed the cursor since opening the document, its end counts as where the cursor is.

The whole transcript of a recording, as recognised, MUST go in a [layer](../overview.md#layer) of its own, which all its [passages](#writing-while-recording) share.
The editor MUST set it apart with a space from a word it would otherwise run into.
It MUST NOT change or remove any text already in the document.
Anything the editor then tidies MUST be in layers above that one, so that the author can see and unapply it.
The author's own changes MUST NOT go in any of these layers: the next one MUST start another layer.
Undo MUST NOT act on them.

Where a transcript can't be put in, because the document is closed, shows a [preview](../overview.md#preview) or is being written somewhere else, the editor MUST keep the transcript with the recording, and the author MUST be able to put it in later without having it transcribed again.

## What isn't the text

While dictating, an author also says things that aren't meant for the text.
Where it can, the editor MUST have each sentence of a transcript sorted by an AI model into one of these kinds, and mark all but the text itself in floating classification layers of the document.

| kind | the author | marked in |
| --- | --- | --- |
| text | says what is meant for the document | nothing |
| note | thinks aloud about the story, its world or its wording | "Notes" |
| instruction | says how something should be written, punctuated or formatted | "Instructions" |
| marker | says who is speaking, or that they are coming back to the text | "Instructions" |
| spelling | spells out a name or a word | "Instructions" |
| correction | replaces the wording they just said | "Retakes" |
| retake | says a phrase again to get it right | "Retakes" |

The number of something in a list, such as "3.", is not a sentence of its own.
Sentences next to each other that are marked in the same layer MUST make one area.
A document has at most one layer of each name for this: later transcripts are marked in the one it has.
One that the author renamed is theirs, and later transcripts are marked in another.

The author MAY choose what sorts them: the service that the server uses, one of the models that run [in the browser](#recognition-in-the-browser), or nothing.
While a model in the browser does, the text MUST NOT be sent anywhere to be sorted.
Where recordings are recognised in the browser and the service would still be sent their text, the editor MUST say so.

Marking MUST NOT add, change or remove any text, and nothing the author says MUST be carried out: instructions are for the author, when they edit.
The AI model MUST only choose between the kinds.

Sorting MUST NOT delay the transcript: it goes in as soon as it is ready, and the marks are added to it once they are, wherever it has moved to and whatever has been written since.

Where a transcript can't be sorted or marked, it MUST stay in without marks, and the editor MUST say so.
A server without a service to do it with, or that may not use it for this author, need not say so.

> [!NOTE]
> The service is tied to one person's plan with its provider, so for now the server uses it only for the account that was created first.

## Fillers

The hesitation sounds "um", "uh", "uhm" and "erm", however long they are drawn out in writing, MUST be left out by a transformation layer of their own, applied from the start.
That layer MUST be missing when there are none.
It MUST also leave out the punctuation that set a filler apart, and give a capital to the word that then begins the sentence.
It MUST NOT change any other word.
A filler that is part of a longer word, such as "uh-huh", MUST be kept.
