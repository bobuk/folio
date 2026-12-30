# The page for a phone

`web/` is a page that opens your shared documents in a browser, on a phone or on another computer. You read
there, choose, ask, instruct, reply and press Done, also with no connection: what you did waits in the browser
and goes to folio later.

This page tells how to build it, serve it and use it. What the service between the two can see is in
[relay.md](relay.md), the rules of the page in [SPEC.md](../SPEC.md), §10.1.

- [Building it](#building-it)
- [Trying it on one computer](#trying-it-on-one-computer)
- [Serving it](#serving-it)
- [Connecting a phone](#connecting-a-phone)
- [Using it](#using-it)
- [With no connection](#with-no-connection)
- [When the document changed meanwhile](#when-the-document-changed-meanwhile)
- [Taking the access away](#taking-the-access-away)
- [Whom you trust](#whom-you-trust)
- [Working on the page](#working-on-the-page)

<img src="phone.png" width="320" alt="The page on a narrow screen: a decision with its options, the agent's recommendation, and the buttons for the next decision and Done at the bottom">

(The document in the picture is the made-up one of [the example](#trying-it-on-one-computer).)

## Building it

You need Node 24 or newer with `npm`. From the root of this repository:

```sh
cd web
npm ci
npm run build
```

`web/dist` is the page now: a few files that any static server can give, with nothing to run on the server.
`npm run build -- --out FOLDER` puts them elsewhere; a folder with other files in it is refused.

The page has blindrelay's npm client in it, of the revision folio itself is built with,
`388b4d51cfd17c7e0e28437bbd7e51f2c1a15c58`. `about.json` beside the page names it, with every package that went
in and its licence. Build the page again when you update folio.

## Trying it on one computer

Install the server of blindrelay once ([relay.md](relay.md#trying-it-on-one-computer) has the command). Then,
from the root of the repository, one command is the service and the page:

```sh
blindrelay --listen 127.0.0.1:7373 --app 127.0.0.1=web/dist
```

In another terminal make a document to try. It is a plan of nobody; the command starts no agent, shares nothing and
writes only `try-phone/picnic.md`:

```sh
cargo run -p folio --example folio_phone -- try-phone
folio share address ws://127.0.0.1:7373
folio share on try-phone/picnic.md
folio share invite try-phone/picnic.md
```

Open `http://127.0.0.1:7373/` in a browser and paste the text of the code. The window does the same as the
three `folio share` commands: `folio open try-phone/picnic.md`, then «Access from other devices».

This works on the same computer only. A phone needs `https://`: with plain `http://` a browser gives a page no safe place for
its key, and the page says so.

## Serving it

The server of blindrelay gives the page with `--app HOST=FOLDER`: whoever asks for `HOST` gets the files of
`FOLDER`. Nothing in blindrelay changes for it. Give the page **a host name of its own**: a browser keeps what
it stores by the name, so another page under the same name could read the documents.

Copy the page to the server, for example to `/srv/folio-page`, and start the server with it:

```ini
[Unit]
Description=blindrelay with the page of folio
After=network-online.target

[Service]
ExecStart=/usr/local/bin/blindrelay --listen 127.0.0.1:7373 --behind-proxy --app folio.example.org=/srv/folio-page
DynamicUser=yes
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

It speaks plain HTTP, so a proxy with TLS stands before it. For Caddy:

```
folio.example.org {
	reverse_proxy 127.0.0.1:7373
}
```

Then, once on your computer: `folio share address wss://folio.example.org`. The address must be one that the
phone reaches too: it is in the code. When a service of blindrelay runs already, add the `--app` option to it and keep
its address.

For a new version put the new files in the place of the old ones. A browser fetches the new
version at its next visit and shows it from the visit after that. What it keeps stays.

## Connecting a phone

1. In folio's window press «Access from other devices», turn the access on and press the button for an
   invitation. Or run `folio share invite FILE`.
2. Open the address of the page on the phone.
3. Press «Take a photo of the code» and take a picture of the code. Or paste its text. The picture is read in the
   browser and kept nowhere.

The document opens. A code is good for one browser, once, for five minutes, and opens one document; another
document needs a code of its own. The browser keeps its key, so it is let in only once. Before that the page has
nothing to show: neither documents nor their names.

When you give folio another service (`folio share address`), enter a new invitation in the page, also in one that
is open: the browser goes to the new address with its key, its documents and what it did not deliver yet.

You can close the window: the helper of folio keeps the connection while the document is shared.

**On an iPhone** Safari may erase what a page keeps when you did not open it for seven days. Add the page to the home
screen first and take the photo of the code *there*: an icon on the home screen has a storage of its own,
which is not erased like that. A private window forgets everything when it closes.

## Using it

- The short summary is at the top, then the blocks, each with its discussion. A decision that waits has a red
  border; the agent's recommendation, the choice and whose it is stand at the options.
- **Choose** with the circle beside an option, or write an answer of your own.
- **Ask about words**: select them in a text, or in the question, a name, a text, an own answer or the
  reason of a decision, and press «Ask» or «Instruct» at the bottom. «Ask or instruct» under a block is about all of it.
  An instruction is work for the agent and is in the result of the document.
- **Words of several blocks** are one question: it is on the first of them, and the agent gets all the words. **Words of
  a message** give «Reply»: your reply quotes them. «Copy» at the bottom copies what is selected.
- **Next decision** goes to the next one that waits, in the order of the document and around. It chooses nothing.
- **Done** is ready when folio says that nothing holds the document; until then the reasons stand above it.

What the agent or the window writes comes by itself. The words you read and the field you write in stay where
they are on the screen.

The page speaks English, Russian or Ukrainian, by the browser; the document gets your words only. Editing a
text, taking or declining a suggestion, closing a thread and opening a finished document again are done in the window;
the page shows them.

## With no connection

The page opens without a network once it was opened with one and all its files came; when one did not, the open page
tries again by itself. It has the last state of each document that you
opened, the place you read at, the words you did not send, and what you did that folio does not have yet. The
bottom says that there is no connection, and how much is not delivered.

When the connection is back, or you open the page again:

1. it asks folio what this browser may still open, before anything else;
2. it asks what became of the act whose answer was lost;
3. it reads the document as it is now;
4. it sends the rest, in the order you did it, one after the other.

An act keeps its id and its words from the first sending on, so folio does it once however often it is sent. It leaves
the browser only when the answer of folio is written down. A bad connection or a computer that sleeps erases
nothing.

Every document has a queue of its own. Two tabs of a browser show one queue, and one of them sends it.

«Kept in this browser» under a field means that the words are on the disk. When the browser could not keep them, the page says
so and leaves them on the screen: copy them before you close it.

## When the document changed meanwhile

**A choice or an own answer** is for the decision you saw. When somebody chose something else or the agent
changed the words, folio does not get it. You see the decision as it is now and your answer below it, and choose
again: that is a new act on the new words.

**A question on words** follows them when they only moved. When they are gone, or are in several places now, it waits
until you select the words again and press «Put my question here». It never becomes a question about the whole block.

**What you did after it** waits too, in its order, and is not lost.

**Done** goes last, when everything before it is with folio and nothing is held. It carries the decisions as you
saw them. When one of them is another by then, the document stays open and you press Done again. folio checks
once more by its own rules, and an answer that got lost does not finish a document twice.

**What you do after Done** takes it back while it has not left: a new choice, an own answer, a question or a reply. It is
delivered, the document stays open, and you press Done again. When the connection went while Done was on its way,
the page asks folio first. If folio has it, the document is finished, and the page shows what came too late; if not, that
Done is not sent any more.

## Taking the access away

| On the computer | What it does |
|---|---|
| `folio share revoke DEVICE` | This browser loses every document of this computer, and its key |
| `folio share off FILE` | Every browser loses this document; they keep the others |

A browser with a connection erases the document, the words you did not send, the queue and, when nothing is left
to it, the key, at once. One that is away does it when it comes back, before it sends anything.

**Nobody can erase a copy from afar before that.** A phone with no connection still shows the last state it had. The
same is true when you turned off the last document and folio's helper ended: a browser learns of it when
something is shared again. For a lost phone its lock is what protects the copy.

## Whom you trust

The messages between the page and your computer are sealed: the service passes them on and cannot read them. But
**whoever serves the page can change it**, and a changed page can read all that you can. So serve it yourself, or take it
from somebody you trust with the documents, over HTTPS. More on this is in
[relay.md](relay.md#trust-boundaries).

In the browser the documents, the queue and the key of this browser are in IndexedDB of the page's address, not encrypted by the
page: who can use the unlocked phone, or another page at the same address, can read them.

A document is only text to the page:

- HTML in it is shown as words, and no script of it runs;
- it loads nothing: a picture is its description, a diagram its text;
- only links to the web (`http`, `https`, `mailto`) can be pressed; a link to a file or to a program is text;
- the page has no way to a file, a command, the agent, a task or the sharing: only
  [the calls of a device](relay.md#the-api-for-a-device), of which it uses choosing, asking, replying and Done.

Codes, keys, device ids and the queue never go into the document, to the agent or into its result.

## Working on the page

```sh
npm run check
npm test
npm run browsers
```

in `web/`: the types, the rules with no browser, and the browsers for the tests of the whole way. These are in
`crates/folio/tests/phone.rs`: they build the page, start the service and folio, and use the page in Chromium and in
WebKit, narrow and wide.

```sh
cargo test -p folio --test phone
```

`npm run browsers` gets both browsers once. On Linux WebKit needs libraries of the system; with `apt` they are
unpacked beside the page, with nothing installed. The tests fail when a browser does not start.
