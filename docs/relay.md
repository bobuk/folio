# Documents on another device

You can open one of your documents on a phone or another computer: read it, ask, choose, finish it. The
document stays on your computer. The device talks to folio there through a
[blindrelay](https://github.com/bobuk/blindrelay) service, which passes sealed messages on and cannot
read them.

This page is for the person who shares a document and for whoever writes a page or an app for the
device. The commands are in [commands.md](commands.md#documents-on-your-other-devices), the design in
[SPEC.md](../SPEC.md), §10.

- [What you need](#what-you-need)
- [Sharing a document](#sharing-a-document)
- [The helper](#the-helper)
- [What is kept, and where](#what-is-kept-and-where)
- [Trust boundaries](#trust-boundaries)
- [The API for a device](#the-api-for-a-device)
- [Lost answers and recovery](#lost-answers-and-recovery)
- [Gaps](#gaps)

## What you need

Sharing is off until you turn it on. It needs the address of a blindrelay service; folio comes with
none and runs none. The device needs a page or an app: folio has [a page](phone.md) that you build and
serve yourself, from the same service or from anywhere else.

Folio is built and tested with one revision of blindrelay, for its Rust library, its server and its
npm client: `388b4d51cfd17c7e0e28437bbd7e51f2c1a15c58`.

### Trying it on one computer

Install the server of that revision once:

```sh
cargo install --locked --git https://github.com/bobuk/blindrelay --rev 388b4d51cfd17c7e0e28437bbd7e51f2c1a15c58 blindrelay-server
```

Then one command is the service and the web server of a page. `page` is a folder with an `index.html`
([building folio's own page](phone.md#building-it)):

```sh
blindrelay --listen 127.0.0.1:7373 --app 127.0.0.1=page
```

`http://127.0.0.1:7373/` is the page now, and an unknown path is its `index.html` too. In another
terminal:

```sh
folio share address ws://127.0.0.1:7373
folio share on plan.md
folio share invite plan.md
```

`ws://` has no TLS and is for a trial on one computer. A service for real use stands behind a proxy
with TLS; its address is a host name (`relay.example.org`) or `wss://…`, with a certificate that the
public web trusts.

## Sharing a document

<img src="share.png" width="720" alt="The window with the panel «Access from other devices»: the service, the helper, the QR code and the text of an invitation, and a device with its button to revoke">

(The service, the device and the code in the picture are made up.)

The window has the same controls under «Access from other devices» in its bar. It works on the same files; what one
changes the other shows.

| Step | Command | What happens |
|---|---|---|
| Address | `folio share address ADDRESS` | Kept for all documents. A new address voids the open invitations and moves the connection |
| Turn on | `folio share on FILE` | The document gets an id for devices. The first one starts the helper |
| Invite | `folio share invite FILE` | A code for one device and this document, as a QR code and as text |
| Cancel | `folio share cancel ID` | The code is void |
| See | `folio share devices`, `folio share status` | Who was let in, who is connected, the helper, its connection |
| Revoke | `folio share revoke DEVICE` | The device loses all documents; its open sessions end |
| Turn off | `folio share off FILE` | Every device loses this document; its invitations are void |
| Stop | `folio share stop` | Everything above for all documents, then the helper ends |

**An invitation** begins with `folio1:`. It works for five minutes and for one device: the first one
that pairs with it uses it up, also when two try at the same moment. A used, cancelled or old code is
void for good. The code is a secret: whoever has it in these minutes can open the document. Show it to
the device's camera, or copy the whole text.

**A device** is known by its key, which it proves at every connection. The name and the kind it gives
are only words on your screen: two devices can say the same, and a stranger can say anything. Look at
the id too. An invitation gives the right to its own document only; to open another one the same
device needs an invitation of that document.

**Turning off is not a pause.** When a document is shared again it has a new id, and every device
needs a new invitation. Neither does a device come back after `revoke`: it needs a new invitation,
and gets only what that one gives.

`revoke`, `off` and `stop` take the right away at once, in the file, and then wait up to five seconds
until the helper has ended the open sessions. If it is slower the command says so.

An agent that you called from the window (`FOLIO_RUN` is set) cannot use `folio share`.

## The helper

The connection to the service is kept by one process, `folio share helper`. Folio starts it; you never
need to.

- One for you, whatever number of windows and commands ask for it, and for all shared documents.
- It makes one connection out, to the address you set. It listens on nothing.
- It stays when the window closes and when the terminal closes. After a restart of the computer it
  comes back with the next `folio share on` or the next window of folio.
- When the connection is lost it tries again, up to three seconds apart. `folio share status` and the
  window tell that it is lost and how often it was.
- It ends when the last document is turned off. With nothing shared it never starts, and folio makes
  no connection.
- `folio share stop` turns the access off first and ends the process then, so nothing starts it
  again: not itself and not a window. One that does not answer for five seconds is killed.

Your document does not wait for any of this. With the service down, reading, writing, `folio pending`,
`folio wait` and the window work as ever. A device cannot do anything then: the service keeps no
messages for later.

## What is kept, and where

Nothing about sharing is in the document or in its project. It is in folio's own folder
([where that is](format.md#folios-own-files)):

| File | What it has |
|---|---|
| `share/access.json` | The address, the computer's secret key, the shared documents with their paths, the open invitations with their secrets, the devices with their keys and rights |
| `share/access.lock` | Held while that file changes |
| `share/helper.lock` | Held by the helper as long as it lives |
| `share/helper.json` | What the helper says of itself: its process, its connection, who is there |
| `actions/` in the folder of a document | What devices did to it: each action with its answer, and an action that was broken off |

`share/` is closed to other users of the computer (0700, the files 0600). The computer's key is made
with the first shared document and stays after `off` and `stop`; delete `share/` after `folio share stop`
to forget everything. The answers to actions stay as long as the document is shared; the first action
after it is shared again drops those of before.

## Trust boundaries

**The service** sees no document. Folio's messages are sealed between the device and your computer with
keys that never go through it. The service does see, and can keep:

- the routing id of your computer, made from its public key, and the network addresses of both ends;
- when they are connected, when they talk, how many messages, how long each one is;
- that it is folio or not, as far as sizes and times tell.

It can also cut the connection. It cannot let a device in, and it cannot act as one.

**The page.** A device that uses a web page trusts whoever serves it. The page holds the device's key
and shows the document, so a page that was replaced (by the owner of the server, by somebody who broke
into it, by a bad proxy) can read and send all that you can, *although the channel is encrypted*. The
encryption protects the messages on their way, not from the program at the end. When the service serves
the page too, you trust it that much. Use a page from a server of yours or of somebody you trust, over
HTTPS.

**The device.** Whoever holds an unlocked device with access can do what you can do from it. Lost it?
`folio share devices`, then `folio share revoke`.

**A code** is a secret for five minutes. Do not send it through a chat you would not send the document
through. Folio does not write codes to a log; your terminal keeps what it printed.

**Your computer.** Any program that runs as you can read `access.json` and the documents, and can run
`folio share`. Folio does not protect from those.

**What a device can never do:** choose a file, see a path, a document that is not shared with it, or what
you typed and did not send; act as the agent; start, bind or stop an agent; create tasks; share or
revoke. An unknown id, the id of another document and one that is not shared any more get the same
answer.

What the tests check about this (`crates/folio/tests/relay_transport.rs`) is that nothing of the document,
no code and no key was found in what the service received, sent and logged. That is a check of folio's use of
the library, not a proof of its cryptography.

## The API for a device

A device pairs and connects with a blindrelay client: `pair` and `connect` of the npm package, or
`blindrelay::device` in Rust. The prefix is `folio1`. After that it makes calls: a method, a path and a
JSON body; the answer is a status and a JSON body.

| Call | Body | Answer |
|---|---|---|
| `GET /documents` | none | `{"documents": [{"id", "title", "done"}]}`: only those this device may open |
| `GET /documents/{id}` | none | A snapshot |
| `GET /documents/{id}/changes` | `{"after": VERSION, "wait": MS}` | A snapshot as soon as the version is not `after`, else `{"version", "unchanged": true}` when the time is over |
| `POST /documents/{id}/actions` | `{"action": ID, "op": {…}}` | What came of the action |
| `GET /documents/{id}/actions/{action}` | none | The answer to an action of this device, once more |

Everything else is `404 no_call`. A document in the list that cannot be read at the moment has
`"title": null, "unreadable": true`.

### Documents and snapshots

A document's id is random, made when it is shared, and means nothing outside of the API. It is not a
path and not the title.

```json
{
  "id": "8d0f…", "title": "Offline mode", "done": false,
  "document": {"meta": {}, "blocks": [], "threads": []}, "text_edits": true,
  "versions": {"goal": "a1b2c3d4"},
  "readiness": {}, "ready": false,
  "pending": ["t0001.1"],
  "agent": {"listening": true, "working": [{"message": "t0001.1", "note": null}]},
  "outcome": null,
  "version": "5c0e…"
}
```

- `document` is the model of folio (SPEC §2): blocks, decisions, threads, suggestions.
- `text_edits` is false for [ordinary Markdown](commands.md): its text is not folio's to write, so `edit` and
  `accept` are refused (422) and a page offers no editor. Everything said about it works as for any document.
  With no title in the file `title` is `null`: the name of a file does not go to a device.
- `versions` are the versions of the blocks, for `base` in an action.
- `readiness` is what holds Done, `ready` that nothing does.
- `pending` are the messages that wait for the agent, as `folio pending` has them.
- `agent` is whether one listens and what it works on now.
- `outcome` is the result of a finished document, else `null`.
- `version` names this very state, with that of the agent. Compare it only for being equal.

### Subscriptions

A device follows a document with `changes`: it sends the `version` it has and waits, at most 25,000 ms
(also the default), and calls again with the version it got. Each answer is the whole state, so a device
that was away for an hour needs nothing special: its next `changes` brings what is now, with no list of
missed events to repeat. A right that is taken away ends a running wait with `404 no_document`.

blindrelay's own event stream works but carries nothing; see [Gaps](#gaps).

### Actions

This is the whole list. Each one is what the person can do in folio's window, and is written as the
person's: there is no field for an author, and an unknown field or an unknown `do` refuses the call.

| `do` | Fields | In the window |
|---|---|---|
| `ask` | `block`, `text`, `kind`?, `range`? with `base`, `selected`? | A question or an instruction about a block or some words of it |
| `ask_part` | `block`, `words`, `text`, `kind`?, `selected`? | The same about words of one part of a decision |
| `reply` | `thread`, `text`, `kind`?, `selected`? | Goes on in a thread |
| `set_kind` | `message`, `kind` | Makes a question an instruction, or back |
| `pick` | `block`, `option`, `base` | Chooses an option, counted from 0 |
| `own` | `block`, `text`, `base` | An own answer to a decision |
| `edit` | `block`, `text`, `base` | New text of a block |
| `accept` | `suggestion`, `base` | Takes a suggestion of the agent |
| `reject` | `suggestion` | Declines it |
| `close`, `reopen_thread` | `thread` | Closes a thread, opens it again |
| `done` | `decisions`? | Finishes the document |
| `reopen` | none | Opens it again |

`decisions` of `done` are the versions of *all* decisions as the person saw them, `{"store": "a1b2c3d4"}`, from
`versions` of the snapshot. With it folio finishes only a document that has exactly these: a decision that
changed or came is `409 stale`, one that went `404 no_block`, and one that somebody changes in the file at that very
moment `409 clash`; the document stays open. Send it when the person may have decided some time ago. Without it `done`
asks for the readiness only.

`kind` is `question` (when it is not given) or `instruction`. `base` is the version the person saw. A
range is `{"start", "end"}` in characters. `words` of `ask_part` are `{"part", "option"?, "seen", "range"}`:
the part, its option and its text as the person saw them, and the characters of that text.

`selected` is `{"text", "blocks"?, "of"?}`: all the words the person selected, when the place of the action cannot say
them. For words of several blocks or parts, `ask` or `ask_part` is on the first of them and `blocks` names all; for
words of a message, `reply` goes to its thread and `of` is the message. `text` is 64 KB at most. A folio older than this
field refuses the call (`400`).

```json
{"action": "0f3c9a52-ask-1", "op": {"do": "ask", "block": "goal", "text": "Why one file?"}}
```

```json
{"changed": true, "events": [{"id": "…", "event": "question", "block": "goal", "thread": "t0001", "message": "t0001.1", "suggestion": null}], "kept_aside": false}
```

`changed` is false when the document was so already. `events` are those the agent gets. `kept_aside`
says that folio found parts of the file lost and kept its last version in a conflict copy on the
computer.

An action goes the way of the window's: the same lock, the same merge with an edit somebody makes in the
file, the same preconditions, readiness and events.

**The id of an action** is made by the device, a new one for each thing the person does: 8 to 64
letters, digits, `-` and `_`. A device that did not get an answer sends *the same id with the same op*
again. It gets the first answer, and nothing is done twice.

### Refusals

The body is `{"rule", "message"}`; `rule` is for the program, `message` for a log.

| Status | `rule` | What to do |
|---|---|---|
| 400 | `malformed`, `invalid…` | The call is wrong; a mistake in the page |
| 404 | `no_document` | It is not there, or not for this device. Ask for `/documents` again |
| 404 | `no_call`, `no_action` | No such call; no such action was done |
| 404 | other | The block, thread, message or suggestion is not there any more. Read the document again |
| 409 | a stale version, with `current` | It has changed since. Read it, show it, let the person decide again with a new id |
| 409 | `clash` | Somebody changed the same part in the file at that moment; that change stays. As above |
| 409 | `action_reused` | This id was another action |
| 413 | `too_long` | A text is longer than 64 KiB |
| 422 | `done`, `refused`, other | The document does not take it as it is now |
| 429 | `busy` | More than 16 calls of this device run at once |
| 503 | `unreadable`, `failed` | It cannot be done now. Send the same id again later |

A device that lost all its rights hears it: its session ends (`revoked` in the client), and when it was away, it gets
one session at its next `connect`, where every call is `404 no_document`, and which ends the same way. So `404
no_document` to `GET /documents` means that nothing is left to it. The end can come before the answer. A device that
nobody let in cannot open a session, and nobody can while nothing is shared. Any status 0 or a closed session means
the computer is not there: folio did not hear the call, or its answer was lost. Connect again, then send the same
action again.

### Connecting again

1. `connect` with the kept key, then `GET /documents`: what this device may open now. Forget what is not in it.
2. For each action with no answer: send it again with its id, or ask
   `GET /documents/{id}/actions/{action}`. The answer is the saved one, as it was *then*.
3. `GET /documents/{id}` for the document as it is *now*. A saved answer never has the document in it.

The service keeps nothing for a computer that is away. What the device wants to do then, it keeps
itself.

## Lost answers and recovery

An action, its events and its answer are one change, though they are in several files.

1. Under the lock of the document folio looks for the id among the answers it has. The same request gets
   that answer, another one is refused.
2. It asks for the device's right once more, and holds it until the action is over.
3. It makes the change on copies of the document and of folio's files in `actions/stage/`, with the
   answer beside them. Killed here, nothing has happened.
4. It writes the manifest. From here the action *is done*, whatever comes.
5. It puts the files in their places, adds the answer to `receipts.jsonl` and removes the manifest.

Whoever takes the document's lock next, the helper, a window, `folio` in a terminal, first finishes what
was broken off after step 4. So the same action sent again after a crash finds its answer, with one
question in the document and one event for the agent.

An editor does not take the lock. When you saved the file between two of these steps, your edit is
merged with the action, as at every write of folio; when both changed the same part, yours stays and the
action is answered with `clash`.

Of ordinary Markdown the action changes the annotations beside the file (`.folio/<name>.annotations.json`) and
never the text, so your edit of the text needs no merge. When something else was put in the place of the
annotations meanwhile, that stays, the action is answered with `clash`, and a readable copy with it is among
folio's own files.

A refusal is kept as an answer too, except 503.

## Gaps

What blindrelay at `388b4d51cfd17c7e0e28437bbd7e51f2c1a15c58` does not have, and what folio does. None of
these is worked around with another protocol or other cryptography.

1. **Its event stream does not know the device.** `Handler::subscribe` and `Handler::events_since` get no
   `DeviceInfo`, so one stream goes to all devices. *Affects:* the right to a document at each subscription
   and each replay. *See it:* let two devices in to two documents and `subscribe(0)` from both; the handler
   cannot tell them apart. *Folio:* the stream is empty; `changes`, a call with a proved device, is the
   subscription, and the right is asked every 200 ms while it waits.
2. **Offers are made inside of the daemon, for ten minutes if nothing is said.** `DaemonHandle::offer`
   takes another time, but only the process with the connection can call it. *Affects:* invitations of
   five minutes, made by a command or a window. *See it:* `OFFER_TTL` in `pairing.rs`; `offer` needs a
   `DaemonHandle`. *Folio:* it makes the code with `PairingCode::fresh`, keeps it with its own end, and
   answers `DeviceStore::take_offer` only within the five minutes; `add` checks once more.
3. **A pairing cannot be refused after the offer is taken.** `DeviceStore::add` returns a device, not an
   answer. *Affects:* cancelling and expiry at the very moment of a pairing. *See it:* cancel the
   invitation between `take_offer` and `add`. *Folio:* `add` gives no right and says the device is
   revoked; every call of that session is refused and the helper ends it.
4. **An offer is used up when it is taken**, not when the device is in. *Affects:* the first *successful*
   pairing. *See it:* cut the connection of a device after its first message. *Folio:* the invitation is
   void then, on the safe side; the person makes a new one.
5. **No notice of the connection.** There is `DaemonHandle::connected(within)` and no event for a break.
   *Affects:* the status. *See it:* stop the service; nothing is called. *Folio:* the helper asks ten times a
   second. A break shorter than that can go unseen.
6. **No notice of a session.** The handler does not hear that a device came or left. *Affects:* the list
   of connected devices. *See it:* connect and call nothing. *Folio:* «connected» is a device with a call
   running or one in the last 30 seconds; a device that follows a document always has one.
7. **No crypto provider for TLS.** The library uses rustls and chooses none. *Affects:* `wss://`. *See it:*
   connect to a `wss://` address in a program that installs no provider. *Folio:* it installs `aws-lc-rs`.
   Only the public roots built into the library are trusted: a service with a certificate of your own
   authority does not work.
