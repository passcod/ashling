---
id: DIC
---

# Dictation

Applies to recording the author's voice, turning a recording into text, and the document made from that text.

## Recording

The author MUST be able to record their voice in the editor, whether or not they are signed in or have a connection.
The editor MUST save a recording as it is made, so that closing the editor or losing power loses no more than its last few seconds.
Where part of a recording can't be saved, the editor MUST tell the author, and MUST keep trying to save it.
Recording MUST go on until the author stops it or leaves it, however long they are silent.
Where recording ends for any other reason, the editor MUST tell the author.
The editor MUST show that it is recording for as long as it is.
The editor SHOULD ask the browser not to filter noise or echoes out of a recording.

## Recordings

A recording MUST be kept until the author deletes it, whatever happens to its transcription.
The editor MUST list the recordings in the browser with the latest first, and the author MUST be able to play, save to a file and delete each.
The author MUST be able to add a recording from an audio file.
Recordings MUST stay in the browser they were made in, except to be transcribed when the author asks.
The editor MUST tell the author that they do.

## Transcription

A recording MUST be sent to be transcribed only when the author asks for that recording.
The server MUST refuse to transcribe for anyone who isn't signed in.
The server MUST NOT keep recordings or transcripts, and MUST NOT write their contents to its logs.
The credentials for a speech recognition service MUST NOT be given to browsers.
Transcripts MUST be asked for as spoken, with nothing left out or rewritten.

The author MUST be able to give names and unusual words for the recognition to expect.
These MUST only be used as hints: the editor MUST NOT replace anything in a transcript with them.

Where a recording can't be transcribed, the editor MUST say why, and the author MUST be able to try again.

## Document from a transcript

Transcribing a recording MUST make a new document, and MUST NOT change any document already there.
The whole transcript, exactly as recognised, MUST be the document's first [layer](../overview.md#layer).
Anything the editor then tidies MUST be in layers above that one, so that the author can see and unapply it.
The author's own changes MUST go into another layer again.

## Fillers

The hesitation sounds "um", "uh", "uhm" and "erm", however long they are drawn out in writing, MUST be left out by a transformation layer of their own, applied from the start.
That layer MUST be missing when there are none.
It MUST also leave out the punctuation that set a filler apart, and give a capital to the word that then begins the sentence.
It MUST NOT change any other word.
A filler that is part of a longer word, such as "uh-huh", MUST be kept.
