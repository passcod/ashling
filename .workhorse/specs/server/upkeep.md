---
id: UPK
---

# Upkeep

Applies to what the server does each day with the documents in [accounts](accounts.md), without any device taking part.

## Schedule

The server MUST do its upkeep once on each day, in UTC, that it runs at any time.
Something other than a visitor MUST see to it that the server runs at least once a day.
If upkeep couldn't be finished, it MUST be tried again within about an hour while the server runs.
The operator MUST be told, without having to look, when upkeep has not been finished for more than a day.
Trouble with one document MUST NOT keep the others from their upkeep.

## Backups

Each document that changed since its last backup MUST be backed up, unless it was [removed](#removal).
A backup MUST be a copy of the document exactly as it was kept, at `backups/<account>/<document>/<day>`, with the day written as `YYYY-MM-DD`.
A backup MUST NOT be replaced by a later one.

The latest backup of a document MUST be kept for as long as the document is.
An earlier one MUST be kept for 28 days after the next one was made, and then deleted.
All backups of a document MUST be deleted between 28 and 30 days after the document was removed, or was found to be missing from its account.

> [!NOTE]
> Backups guard against the server losing a document or keeping a bad version of it.
> They are kept beside the documents, so they don't guard against losing everything at once.

## Restoring

The operator can list the backups of a document, and restore it as it was on a given day, with a command on the server.
Restoring MUST add a separate document to the same account, marked as [the other version](../document/syncing.md#conflicts) and not deleted, and MUST NOT change or replace any other document.
There MUST NOT be a way to do this over the web.

## Removal

The server MUST [remove](../document/syncing.md#removal) a document once it has been deleted for longer than [deleted documents are kept](../document/document.md#deleting).
A document changed or restored in the meantime MUST NOT be removed.
A document whose content can't be read MUST NOT be removed.
