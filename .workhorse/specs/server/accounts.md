---
id: ACC
---

# Accounts

Applies to who the server recognises, how they come to have an account, and what it keeps about them.

## Identity

An account MUST be a random identifier and the [passkeys](#passkeys) that sign in to it.
The server MUST NOT ask for a username, an email address, a password or any other detail about a person.

A server that isn't set up to keep accounts MUST still serve everything that works without one, and the editor MUST NOT offer accounts there.

## Invites

Creating an account MUST need an invite code, and each code MUST create at most one account, even when it is used several times at once.
A code MUST be random and long enough that it can't be guessed.
The server MUST NOT keep a code in a form it can be read back from.
A code MUST NOT be used up by an attempt that fails or is given up before a passkey is made.

The operator makes an invite with a command on the server, which prints a link that opens the editor with the code filled in.
The code MUST be in the part of the link that a browser does not send to the server.
There MUST NOT be a way to make an invite over the web.

## Passkeys

An author signs in with a passkey and nothing else, without first saying which account is theirs.
A passkey MUST only be accepted when its device has checked that it is the author using it, such as by fingerprint or PIN.
Each request to make or use a passkey MUST be answered within five minutes, and at most once.

A signed-in author can add more passkeys to their account.
A signed-in author can remove a passkey, which MUST also sign out everywhere it was used to sign in.
The last passkey of an account MUST NOT be removable.

A signed-in author can name each passkey, and change or clear its name, of up to 100 characters.
A name is only for telling passkeys apart, and need not be unique.

The editor lists an account's passkeys by name, with when each was added and last used, and says which one was used to sign in on this device.

## Sessions

A browser stays signed in for 180 days, or until the author signs out.
Signing out MUST take effect on the server, not only in the browser.
What identifies a session MUST NOT be readable by scripts, be sent to any other site, or be kept by the server in a form that could be used to sign in.

The server MUST refuse any request concerning accounts that another site's page makes.

## Defaults

An account holds the author's defaults for the [style of documents](../editing/formatting.md#document-style), which a signed-in author can change.
The server MUST take settings and values it doesn't know, of up to 50 characters each, and up to 50 settings.

## What is kept

An account's record MUST be kept at `accounts/<account>`, and an invite's at `invites/<hash>`, where the hash is the SHA-256 of the code in lowercase hexadecimal.
Each is a JSON object with a `version` of 1, and dates are in milliseconds since the start of 1970.

| account field | content |
| --- | --- |
| `version` | the version of the form |
| `created` | when the account was created |
| `passkeys` | for each passkey, its public `key`, its `name` if it has one, when it was `added` and when it was last `used` |
| `style` | the author's [defaults](#defaults), as an object from each setting to its value; left out when there are none |
| `sessions` | for each session, the `hash` of its secret, the identifier of the `passkey` that began it, and when it `began` |

| invite field | content |
| --- | --- |
| `version` | the version of the form |
| `created` | when the invite was made |
| `account` | the account created with it, once there is one |

A change to a record MUST be refused if the record changed since it was read, so that no change is silently lost.
