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

## Implementation options

- **What is stored.** A document is already an operation log, which the core replays. A server can keep the same log per document, appending as operations happen, and the browser can keep its copy.
- **Two devices at once.** Operations record positions in the text as it was when they were made, so two logs that grow separately can't simply be joined. While only one device writes at a time, the server can accept an operation only if it follows the last one it has, and refuse it otherwise. Writing on two at once needs operations to be ordered by the server and rebased, or to refer to atom ids instead of positions.
- **Server.** The core is Rust, so a Rust server could replay and check logs with the same code. The site is on GitHub Pages today, which can only serve files, so accounts need hosting of another kind.

## Open questions

- [ ] **Q1. Who can have an account?** Only the author for now, a few invited people, or anyone who signs up? This decides how much is needed around sign-up, account recovery, limits and abuse.
- [ ] **Q2. Where does it run?** A server the author already has, a small rented one, or a hosting platform? Is there a domain for it, and a budget?
- [ ] **Q3. How much must work offline?** Nothing, carrying on with an already open document through a dropped connection, or opening and writing in any document with no connection?
- [ ] **Q4. Same document on two devices.** Is it enough for now that one device writes at a time, and the other catches up, with simultaneous writing left until voice needs it?
- [ ] **Q5. Signing in.** Passkeys, a link sent by email, an existing account such as GitHub or Google, or a password? Depends on Q1.
- [ ] **Q6. Can the server read documents?** Encrypting them so that it can't would limit what the server can do later for voice, cleanup and search.
- [ ] **Q7. Using it without an account.** Does the editor still work signed out, keeping documents in the browser as now?
- [ ] **Q8. The document already in the browser.** Does it move into the account on first signing in?
- [ ] **Q9. Organising documents.** Is a flat list with titles enough, or are projects or folders needed from the start?
- [ ] **Q10. Deleting documents.** Gone at once, or recoverable for a while?
- [ ] **Q11. Backups.** What loss is tolerable if the server dies, and where do backups go?
