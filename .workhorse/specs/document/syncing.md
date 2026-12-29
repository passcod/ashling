---
id: SYN
---

# Syncing

Applies to how the documents of a signed-in author reach their [account](../server/accounts.md), and from there their other devices.

## Documents in an account

On signing in, every document in the browser that isn't in an account yet MUST move into the author's account, deleted ones included.
Every document in the account MUST be fetched to each browser that is signed in, so that all of them open without a connection.
A document that belongs to another account MUST NOT be uploaded, and the editor MUST say that it isn't in this one.
A document that nothing was ever put in need not be uploaded.

Signing out MUST NOT remove or change any document in the browser, and the editor MUST say that they stay there.
Without an account, or without a connection, the editor MUST work as it otherwise does.

## Uploading

Every change is [kept in the browser](document.md#keeping-the-document) first, and uploading MUST NOT delay it.
Changes MUST be uploaded after a pause in making them, SHOULD NOT be uploaded more than about once a minute on average for one document, and MUST be uploaded on leaving the document.
Changes made without a connection MUST be uploaded once there is one.
The editor MUST show which documents have changes that aren't uploaded.

## Fetching

While the editor is in view and connected, a change uploaded from one device MUST appear on the author's others without them asking.
A fetched version MUST only replace the one in the browser when that has no changes of its own waiting to be uploaded.
A fetched version that can't be read in full MUST NOT replace anything.

## Writing

While connected, at most one place can write in a document at a time: the first to change it, until it closes the document, goes out of view or loses its connection.
Having a document open MUST NOT by itself stop another place from writing in it.
A place is one tab of one browser, and reloading the page MUST NOT make it another.

Everywhere else that has the document open MUST follow along: it MUST show each change within about a second of it being made, MUST NOT let the document be changed, and MUST say why.
Following MUST NOT depend on the changes being [uploaded](#uploading), and what is followed MUST NOT count as uploaded.

The author MUST be able to take over writing from anywhere that follows.
The place that was writing MUST first stop, and hand over everything written there.
If it doesn't answer within about 8 seconds, the author takes over regardless, carrying on from what was last shown.

Changes made in a place before it started following MUST be kept there, and MUST NOT be uploaded while another place is writing.
Once nobody else is, they're uploaded, or are a [conflict](#conflicts).

Without a connection the author can write anywhere, and changes made in two places are a [conflict](#conflicts).

## Conflicts

An upload MUST be refused if the document in the account isn't the version the changes were made to.
The author then chooses which of the two versions to carry on with.
The other MUST be kept, as a separate document marked as the other version, until the author deletes it.
Until the author chooses, both versions MUST stay as they are, and the author can keep working on the one in the browser.

Where one version was deleted and the other changed, the changed one is carried on with, without asking, and the other is kept among the deleted documents.
Two versions that are the same are not a conflict.

## Removal

A document deleted for longer than [deleted documents are kept](document.md#deleting) MUST be removed from the account along with its contents, and from every device.
A document missing from the account without having been removed MUST be uploaded again from any device that has it.

## Stored form

A document is kept at `documents/<account>/<document>` as a [document file](saved-form.md#file), compressed with gzip, with these further fields.

| field | holds |
| --- | --- |
| `edited` | when the text or layers last changed, in milliseconds since the Unix epoch |
| `deleted` | when the document was deleted; left out when it isn't |
| `other` | `true` when this is the other version from a [conflict](#conflicts); left out otherwise |

In place of a removed document there is an object with only `format` and `removed`, which is `true`.
