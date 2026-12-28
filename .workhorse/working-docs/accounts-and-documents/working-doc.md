---
status: draft
---

# Accounts and documents

Keeping an author's documents somewhere more durable than one browser: accounts, several documents, and a server to hold them.

The point is to make the editor usable for real writing, so that open questions about layers can be settled by using it.
Voice input comes after this, and AI-made layers with it, so nothing here should get in their way.

## Behaviour

Already settled, by the author or by the [design notes](../../../docs/design-notes.md):

- An author has an account, and several documents in it.
- A document is still saved as it changes, with no save step, and reloading still changes nothing.
- The editor is a web application first, used across devices. Android and desktop Linux matter most, iOS and iPad less.
- It is one author using several devices, not several authors collaborating.
- Eventually the phone and the computer are inputs to the same live document at once. Last write wins is unsuitable wherever it can lose work.
- The editor is honest about whether work is saved and synced.
- Text stays easy to export, and usable without the application.

### Offline

- The whole editor works with no connection, including opening it, and opening and writing in any document already on the device.
- This comes first, without accounts. Accounts and sync are then added on top: signed out, the editor carries on as it does now.
- Changes made offline are uploaded when the connection returns.

### Accounts

- Signing in is by passkey only. No passwords, usernames or email addresses: an account is a random identifier and the public keys of its passkeys.
- Creating an account needs an invite code, which works once.
- There is no administration interface. The operator makes invites from a console on the server.

### One device at a time

- While online, a document open for writing on one device is read only on the others, which follow along. Any of them can take over writing.
- While offline, nothing enforces that. If the document changed elsewhere in the meantime, uploading is refused, and the author chooses which version to carry on with.
- Proposed: the version not chosen is kept as a separate document, so that choosing wrongly loses nothing.

## Implementation options

### Hosting

- Fly.io, in the author's existing organisation, on its legacy plan: up to three shared-cpu-1x 256 MB machines within the free allowance. One machine is enough, stopping when idle.
- At `ashling.passcod.nz`. The server serves the editor as well, so there is one origin, and GitHub Pages is retired once documents have been moved.
- GitHub Actions deploys main, with a deploy token limited to the one app, held as a secret in a GitHub environment that only main can use.
- The server is Rust, on an async stack that holds long-lived streaming connections well, since voice will be relayed through it to keep provider keys out of the browser.

### Storage

No database. Tigris object storage, which has 5 GB, 10,000 writes and 100,000 reads a month free.

| object | holds |
| --- | --- |
| `invites/<hash of the code>` | when it was made, and the account that redeemed it |
| `accounts/<account>` | the account's passkeys and settings |
| `documents/<account>/<document>` | a snapshot of the document |

- An object per invite, rather than one file of them, means redeeming one can't clobber another. Codes are long and random, so a plain hash is enough. A command on the server binary, run through Fly's console, makes a code, stores its hash and prints it.
- A passkey carries the account identifier it was created with and hands it back on signing in, so there is no need for an index from passkey to account.
- Every write is conditional on the object being the version last read. That is what detects conflicts, and what makes an invite work only once. The write lock can then live in the server's memory: losing it is an inconvenience, not a danger. Tigris documents conditional writes; the exact behaviour is to be checked against the real service.
- 10,000 writes a month rules out uploading every few seconds. Uploading after a pause in typing, at most about once a minute, and when leaving the document, is about 60 an hour at worst. The browser still saves every change at once.

### Snapshots

A document is kept today as its operation log, replayed on opening. Measured natively, typing one character at a time:

| characters | log | compressed | time to replay |
| --- | --- | --- | --- |
| 10,000 | 0.8 MB | 86 kB | 0.2 s |
| 20,000 | 1.6 MB | 175 kB | 0.8 s |
| 40,000 | 3.3 MB | 352 kB | 4.2 s |

Size is fine for one object per document. Time is not: it roughly quadruples with each doubling, and 40,000 characters is only about 7,000 words.
So a snapshot needs to hold the document's state rather than its log, and the core's cost per keystroke, which grows with the document, needs bringing down.

### Things to watch

- Passkeys are tied to the domain they're made on, so the domain has to be settled before the first one is made.
- The browser's storage is tied to its site too, so a document written on GitHub Pages is not visible from the new domain. Saving a whole document, layers and all, to a file and loading it elsewhere would carry it over, and serves as a backup.
- Two tabs open on the same document both write to the same log, which can leave it unable to be replayed. The write lock has to cover tabs as well as devices.
- On Linux, Chrome can use a phone's passkey by scanning a code; Firefox can't, and needs a security key or a password manager that holds passkeys.

### Order of work

1. The editor works offline, without accounts.
2. The core stays fast on long documents, and a document can be saved as its state.
3. Several documents in the browser, one writer at a time across tabs, whole documents saved to and loaded from files.
4. The server, deployed to Fly.io and serving the editor.
5. Invites, passkeys and accounts.
6. Uploading, following along, taking over and conflicts.

## Open questions

- [x] **Q1. Who can have an account?** Decided: the author and people given an invite code.
- [x] **Q2. Where does it run?** Decided: Fly.io, with Tigris object storage and no database, at `ashling.passcod.nz`, deployed from main by GitHub Actions.
- [x] **Q3. How much must work offline?** Decided: everything, and first, before accounts.
- [x] **Q4. Same document on two devices.** Decided: one writes at a time. Not enforced offline; conflicts are detected on uploading and the author picks a version.
- [x] **Q5. Signing in.** Decided: passkeys only.
- [ ] **Q6. Can the server read documents?** Encrypting them so that it can't would limit what the server can do later for voice, cleanup and search. Proposed: it can.
- [x] **Q7. Using it without an account.** Decided: works as now, keeping documents in the browser.
- [ ] **Q8. The documents already in the browser.** Do they move into the account on first signing in? Proposed: yes, all of them.
- [ ] **Q9. Organising documents.** Is a flat list with titles enough, or are projects or folders needed from the start? Proposed: a flat list, most recently edited first.
- [ ] **Q10. Deleting documents.** Gone at once, or recoverable for a while? Proposed: recoverable for 30 days.
- [ ] **Q11. Backups.** What loss is tolerable, and where do backups go? Every device keeps a full copy of the documents it has opened. Proposed: that, and daily copies kept in the bucket for a while.
- [ ] **Q12. Losing a passkey.** With no email or password, losing every passkey is losing the account. Proposed: an account can have several passkeys, added from a signed-in device, and the operator can make a code that adds one to an existing account.
