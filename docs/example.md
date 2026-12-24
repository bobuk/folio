---
folio: 1
title: Offline mode for the notes app
state: open
---

## Goal {#goal}

People open the app on a train and see an empty list. Notes they have read once should open **without a network**, and edits made offline should reach the server later.

q> {#t0001.1 «Notes they have read once» ctx=" and see an empty list. |Notes they have read once| should open **without a" at=54 kind=question}
q> What about notes shared with me that I never opened?
a> {#t0001.2 re=t0001.1}
a> They stay in the list with their title, greyed out. We only know their text after the first open; loading all shared notes up front would be a separate decision.

## Where notes are kept {#store .decision waits=irreversible}

Where does the app keep notes on the device?

- [ ] a) **SQLite**, one table per kind of record {rec}
  - search with `fts5`, no second index
  - one file to back up
- [ ] b) One JSON file per note {#o0001}
- own:

SQLite gives search and safe writes for free. Files are easier to read by hand, but moving away from either later means a migration on every device.

q> {#t0003.1 «file per note» ctx="One JSON |file per note|" at=9 part=option_text option=o0001 kind=question}
q> How many files is that for a large notebook?
a> {#t0003.2 re=t0003.1}
a> A thousand notes are a thousand files. The app reads them all to search, unless it keeps an index beside them.

## Conflicts {#conflicts .decision by=agent}

What happens when a note changed in two places?

- [x] a) Keep both versions and ask {rec}
- [ ] b) The last write wins
- own:

## Steps {#steps depends_on=store}

1. Read notes from the local store first, then refresh.
2. Queue edits while offline and send them in order.
3. Show a small mark on notes that are not sent yet.

q> {#t0002.1 «send them in order» ctx="edits while offline and |send them in order|.\n3. Show a small mark o" at=89 kind=question}
q> Does a failed edit block the ones after it?
