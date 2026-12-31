---
id: SRV
---

# Serving

Applies to what the server gives a browser before anyone signs in, and to what it guarantees about it.

## Addresses

| address | what is there |
| --- | --- |
| `/` | the home page |
| `/privacy` | the privacy policy |
| `/write/` | the editor |
| under `/api/` | what the editor and server say to each other about [accounts](accounts.md), [documents](../document/syncing.md), [transcripts](../voice/dictation.md#transcription) and [models](../voice/dictation.md#recognition-in-the-browser), whose form is not a commitment |
| `/healthz` | an answer of status 200 with no content, for as long as the server can answer requests |

`/write` MUST redirect to `/write/`.
Any other address MUST be answered with status 404.

> [!NOTE]
> Everything the editor keeps in a browser belongs to the address it is served from, so its address is meant to last.

## Pages

The home page and the privacy policy MUST be readable without an account and without running any script.
The text of each MUST come from a Markdown document of its own kept with the source, separate from the readme.
Each MUST link to the other, whatever its document says.

## Editor files

The server MUST have the browser check for a newer version each time it asks for the editor's page or its offline support.
The server SHOULD let the browser keep any other file of the editor for good when the file's address changes with its contents.

## Protection

Pages MUST NOT run scripts, load anything or send anything outside the server they came from.
Pages MUST NOT be shown inside another site's page.
When it links or connects elsewhere, a page MUST NOT reveal its address.
