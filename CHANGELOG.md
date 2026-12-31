# Changelog

## Unreleased

## 0.4.0

In short: the window moves. What changed is shown by a short, quiet motion, your place in the text stays still, and a pen
shows where the agent writes. Everything, one by one:

- The window moves, shortly and quietly. A block the agent rewrote gets its new height smoothly while the words you read
  or selected stay in their place; a choice, a question, an accepted suggestion, the outline, **Remaining N** and Done
  show what changed. Reduce Motion of the system turns all of it off, also while a window is open.
- While the agent works, a pen writes at the question, at the block it rewrites and in the strip at the bottom, with what
  the agent says it does. New words come in one short wave; they can be selected and copied at once.
- A block that waits to be rewritten says so. «The agent is writing» stands there only while the agent works on it.
- The way to a block from the outline or by **Next** ends as soon as you turn the wheel.
- folio-ui: `Host::motion` with `Motion` (`Lively` by default, `Soft`, `Still`), and `Window::motion` for a host's own parts.

## 0.3.0

In short: a new, quieter window. The text is in the middle, the outline opens by a button, one thin strip at the bottom
shows what remains, and Done closes the window. The page for a phone and comments on selected words work more reliably.
Everything, one by one:

- A new window for a document. The text is in the middle, the outline is closed until you press its button or ⇧⌘O, and
  options are plain rows with a letter in a circle. One strip at the bottom has the agent, what remains and Done.
- **Remaining N** opens the list of what holds Done, in the order of the document. **Next** and ⇧⌘J go through that same
  list; they went to new answers and suggestions too, which are marked on the page as before.
- Done closes the window, by the button and by ⌘D. If it cannot be saved, the window stays and says why. On macOS a
  panel with the title and **Open again** stays for ten seconds. A finished document opens from the list to read, with
  **Open again** in its footer.
- The tasks open only when you ask: **Done and tasks…** beside Done, or **Tasks** in a finished document. They opened by
  themselves after Done.
- A document that is open already is not opened a second time from the list: on macOS its window comes to the front, on
  Linux the list says that it is open.
- folio-ui: `Host::completion` with `CompletionDesk`, `CompletionPanel`, `run_completion` and `completion::show_in`, none by default;
  `Parts::done` for a host that finishes in its own way. An ordinary window closes after Done now, whatever
  `Options::close_on_done` says: that is only about Done from elsewhere. folio-look: `Page::decision` and `Spacing::pill` are gone.
- The page for a phone: a document opens by itself after its code also when the first connection gets no answer. It was
  only in the list then.
- The words of a block as it is now beside its open editor, and of the tasks after Done, can be selected. They could not.
- Options in a comparison and versions with no saved text have the menu of the right button on selected words.
- On macOS the menu of the right button is about the word it selects: «Comment» is there when a comment can be written,
  and only then.
- Unsent comments that belong to one place (a heading, the whole block, words of several blocks) are kept apart. A new one
  opened with the words of another, and took its place.
- folio-ui: `Place::AskWide`, a question with all its selected words, given to `Host::keep_unfinished`;
  `Host::keep_selection` is only called for a reply now.
- The page for a phone: a comment on words of several blocks shows them once. The words of its first block were there
  twice.
- The right to create the tasks is free at once when the window that had it is done. For a moment it could look taken,
  when folio started another program just then.
- The page for a phone: when one of its files did not come at the first visit, the page tries again by itself until it is
  kept in the browser. It looked well then, and did not open with no connection until it was opened with one again.
- The page for a phone: it also tries again when the browser gives no answer about keeping it, or gives up without a
  word. It waited for that word for ever. A slow install that goes on is left alone.

## 0.2.0

In short: select and comment on anything you read; the window says what the agent changed, keeps the history of every
block and takes back what you did; plain Markdown opens as it is; notifications; a list of your documents; code in
colours, diagrams and images; and a document can be opened from a phone through a relay that you name. Files of 0.1.0
move by themselves. Everything, one by one:

- Everything you read in the window can be selected: messages, suggestions, the history, comparisons, errors, the state of
  the agent. Selected words have «Comment» and «Copy» beside them and on the right button; start typing to comment. A
  link has «Open» and «Copy link» («Copy path» for a place in a file).
- A comment can be on words of several blocks or parts of a decision: it holds to the first, and the agent gets all the
  words and the blocks. Words of a message are quoted in your reply. In the file, `wait`, `review`, `pending`,
  `show` and `result` this is the optional `selected` ([docs/commands.md](docs/commands.md#comments-on-any-words)); the page for a phone has it too.
- An answer of the agent does not move the words you selected. An option of a decision is chosen by a click when the time
  of a double click is over; a drag and a double click only select, in every host.
- folio-ui: `Host::wide_quotes`, `unfinished_selections` and `keep_selection`, all with defaults. A host that does not
  have them gets the words as a Markdown quote in the text. folio-core: `Message::selected`, `Kind::Quoting`.
- Rune moves to 26f9694c. The window draws the same, but a tooltip has the right greys now: dark in the dark theme, and
  its words are easier to read in the light one. Building still needs Rust 1.99.
- Notifications on macOS and Linux when the agent answered you, a decision waits for you or an edit is finished, while
  the window is not in front of you. The bell in the bar: All, Only when needed (the default), Nothing. A press leads to
  the place, also when the window was closed on macOS. They say how many, never what
  ([docs/commands.md](docs/commands.md#notifications)).
- A second press on a notification of the same open document, right after the first, leads to its place too.
- The number on folio's icon: waiting decisions and answers you did not read, in all open documents.
- On macOS a window now runs from `folio.app`, which folio makes in its own folder: the system notifies for nothing
  else. On Linux the number and the icon need a desktop entry and a dock that shows them.
- folio-ui: `Host::notifications` with `NotificationDesk`, none by default: the window of such a host is as it was. folio:
  `notifications`. New dependencies of the feature `window`: `rune-notify` and `rune-dbus`.
- `cargo run -p folio --example background_notification` opens a made-up plan to try it with.
- Your other devices can open a document: read it, ask, instruct, choose, accept, finish. They reach this computer
  through a [blindrelay](https://github.com/bobuk/blindrelay) service that you name; it passes sealed messages on and
  cannot read them. Off until you turn it on. `folio share address|on|invite|cancel|devices|revoke|off|status|stop`,
  and the same in the window. Folio comes with no service.
- A page for the browser of a phone or another computer ([docs/phone.md](docs/phone.md)): build it from `web/` and
  serve it yourself. It shows a document with its decisions and discussions, takes choices, own answers, questions
  and instructions on selected words, replies and Done, with the next decision and Done under the thumb.
- The page works with no connection: the last state, unfinished input and what you did are kept in the browser and
  delivered in order later, each act once. A choice or a question that meets changed words waits until you decide
  again; nothing is aimed anew for you. What you do after a Done that is not delivered takes that Done back, so a
  document is never finished with a choice you have changed since.
- A browser that lost its access erases its copy, input and queue before it sends anything. A copy that is away
  cannot be erased until it comes back.
- `done` of a device can name the decisions the person saw: folio does not finish a document where one of them has
  changed since. A device that lost its rights while it was away now hears so at its next connection.
- `cargo run -p folio --example folio_phone -- FOLDER` writes a made-up document to try the page with.
- An invitation is a QR code or its text, for one device and one document, for five minutes. A device sees only
  the documents it was let in to; `revoke` and `off` end its open sessions at once.
- While a document is shared one helper process keeps the connection, also with no window. It ends with the last
  shared document; `folio share stop` ends all access and the helper. Nothing waits for the service.
- Ordinary Markdown can be shared too: a device asks and chooses, and the text stays as it is.
- An action of a device is done once, also when its answer was lost or folio was killed in the middle of it.
- [docs/relay.md](docs/relay.md): the calls for a page or an app, what the service and the page can see, what is kept.
- folio-ui: `Host::sharing` with `ShareDesk`, none by default: the window of such a host is as it was. folio: `relay`,
  `host::share`, `host::actions`. New dependencies: `blindrelay` and `rustls` (with `aws-lc-rs`), `tokio`,
  `qrcodegen`.
- `folio open` and every other command take ordinary Markdown as it is, with no `folio fmt`. Folio never changes its
  text: questions, answers and choices are in `.folio/<file name>.annotations.json` beside it, made with the first
  thing said. Threads find their words again after an edit; ones that cannot say whether the words are gone or stand
  in several places. `folio check` and `folio fmt` are as they were.
- A task list of 2 to 6 items in such a file can become a decision: the window offers it, and only the person's
  consent makes it one. Until then the list is text.
- `folio export FILE --output PATH [--include-options] [--include-discussion]`, and «Save a clean copy» in the window:
  the document with no folio markup, in a new file. Nothing is ever overwritten.
- Changed: `show` and the commands of the discussion no longer end with exit 6 on a file that is not folio. A file
  with `folio:` of another version still does.
- folio-core: `markdown::{parse_plain, claims_folio, Notes, Checklist, LostChoice, clean_copy, Include}`. folio-ui:
  `Host::{text_edits, checklists, make_decision, lost_choices, clean_copy, save_clean_copy}`, off by default: the
  window of such a host is as it was. Update the agent skill: `folio agent install claude|codex`.
- `folio` with no command opens a list of your documents: unfinished, recent and done, with a search by
  title, how many decisions wait, whether an agent listens, when and where. A press opens one; one that was
  moved or deleted says so and leaves the list with one press. `folio list [--group open|recent|done]
  [--search TEXT] [--json]` prints the same, also with no window. The list stays on this computer.
- `folio new` needs no FILE: the document goes to `.folio/` at the root of the project, or to `~/folio/`
  outside of one, named by its title, and the command prints the path. `--stdin` reads the body. A FILE you
  give means what it did, except that `-` is no file name any more (`./-` is).
- Folio's own files (lock, merge base, events, status, unsent input, changes, versions, tasks, conflict copies)
  are no longer next to the document but in one folder of yours (`~/Library/Application Support/folio/` on macOS,
  else `$XDG_STATE_HOME/folio/` or `~/.local/state/folio/`), never in a repository. Folio does not change
  `.gitignore` any more.
- Files of 0.1.0 (`<file>.lock`, `.folio/<stem>.*`) move there by themselves when no older folio has the
  document open and none used it for two minutes; until then all versions share them, and a command says why
  they stay. Events or versions that went apart are both kept, and folio says where. What a folio built after
  0.1.0 kept there too moves with them: input not sent (`.folio/<file>.unfinished.json`, from both when there
  are two), `.folio/<file>.changes.json`, `.folio/<file>.tasks.json` and `.folio/<stem>.history`. Documents of
  one stem (`plan.md`, `plan.txt`) no longer share their events.
- folio-ui: `Host::{documents, open_document, forget_document}` with defaults (a host with no list is as it
  was), `run_list`, `List`, `DocumentGroup`, `DocumentRow`. folio: the file host's functions that need
  folio's own files take a `DocFile`, from `Home::doc`.
- Every block has a history. «History» in the window lists its versions, the newest first, with the time, the author
  and the reason, and compares each with the text now. Edits made outside folio are there too, with the time folio
  found them. «Restore this version» puts one back as a new edit; threads, dependencies and other blocks stay,
  and a decision whose words change waits for a confirmation again.
- ⌘Z in the window takes back what the person did there, one action after another: a choice, an own answer, an edit, a
  restored version, a closed thread, an accepted suggestion. When the agent has already reacted, the window shows the
  exact result first; when the same place was changed again, nothing is undone. In a text field ⌘Z is the field's.
  No redo; sent messages and Done are not undone.
- The versions are in `history` in the document's folder among folio's own files, 10 MiB at most for one document;
  the oldest go first. They start with the first change after this release. The Markdown has none of them.
- Two new events in `wait` and `review`: `restore` and `undo`, with `action`, `undoes` and `entry`. An event that is
  void when it is printed has `superseded`. An `undo` or a `restore` of a decision is its current choice. Update the
  agent skill: `folio agent install claude|codex`.
- folio-core: ops `Restore` and `Undo`, `Action`, `preview`, `Preview`, `Stopped`, `Version`, `BlockHistory`. folio-ui:
  `Host::{history, block_history, act, preview, revert, utc_offset}`, off by default: the window of such a host is
  as it was, and ⌘Z does nothing there. `MemoryHost::with_history`.
- The window shows code in the colours of the theme (Rust, Python, JavaScript, TypeScript, Go, JSON, YAML, TOML,
  SQL, shell), draws Mermaid flowcharts, sequence and state diagrams, and shows the images of the project (PNG,
  JPEG, WebP, the first frame of a GIF, SVG), in blocks and in every part of a decision. Nothing runs and
  nothing is loaded from the network; an image outside the project is not opened. What cannot be shown says why, and
  its source or link stays.
- «Copy» on code and diagrams takes the exact source. A diagram or an image opens over the window by a press.
- Words picked in code can be asked about from the very place they were picked at, and «Ask» on a diagram or an
  image quotes all of it. The file, the anchors and the queue are as they were; nothing about the drawing is written.
- They are made beside the window's own work, what is on the page first, within limits
  ([docs/format.md](docs/format.md#code-diagrams-and-images)); the text the person reads does not move.
- Where they are on, a question with code in it is one line in the list of what holds Done.
- folio-ui: `Host::code_media` and `Host::image_files` with `ImageFiles`, `ImageFile` and `Reason`, off by default: the
  window of such a host is as it was. `limits`, `Window::{with_media_jobs, media_work}` with `Jobs` and `MediaWork`,
  `MemoryHost::{with_code_media, with_images}`. folio: `window::media::ProjectImages`. The example
  `folio_code_media` opens or measures a document of 1000 blocks.
- A thread stays with its words. folio finds them again after a paragraph moved, the markup or the spaces changed,
  some words changed, or the text went to another block. Where several places fit, or none does, it does
  not guess: the thread stays at its block with its quote and the reason, and the person chooses the place in the
  window. Opening a file writes nothing; the next save writes the new places down.
- Threads stand beside their words in the window: on the right of them in a wide window, right after their paragraph in
  a narrow one. The pointer on a card lights its words, and on the words their cards. Closed threads are a count at each
  block that opens their history.
- A suggestion replaces exactly the words of its quote where they are now. It cannot be accepted when that place is
  uncertain, or when its thread went to another block after it, also after a save.
- folio-core: `lookup` with `Document::find`, `Found`, `Target` and the limits; `Document::settle_anchors`;
  `Reanchor` and `ReanchorPart` take a `block`, and `Reanchor` the version the words were picked in. The same words
  with the same context on both sides are now `ambiguous` whatever their offsets say.
- folio-ui: `Host::threads_beside`, off by default: the window of such a host is as it was.
  `MemoryHost::with_threads_beside`.
- The window shows what the agent changed since you read it, also what it changed while the window was
  closed: signs for changed, added and removed blocks on the margin and in the outline, a row where a
  removed block stood, their number in the bar and a button to the next one. Your own edits, choices and
  accepted suggestions, and edits of the file by hand, are never marked.
- A press on the sign compares the old words with the new ones: struck and highlighted words, tables cell by
  cell with their rows and columns, every part of a decision. Old options cannot be pressed.
- A change is read when you open it, or when its place was on the screen for a second in the active window
  after you did something there; «Mark all read» reads all that the page shows. A newer edit is never
  read with an older one. Reading does not change the file or anything the agent sees.
- New: `folio remove FILE BLOCK --base V`, refused while the block has a thread or another block depends on it.
- `folio revise|add|remove` take reasons: `--reason-decision BLOCK --reason-choice OPTION|own`,
  `--reason-message MSG`, `--reason TEXT`. The window shows them with the change and leads to their sources.
- The changes, with the earlier words, are in `changes.json` in the document's folder among folio's own files.
  Old documents start with none.
- folio-core: op `Remove`, `BlockChange`, `ChangeKind`, `Passage`, `Body`, `Question`, `Choice`, `Reason`,
  `pair_options`. folio-ui: `Host::{changes, read_changes}` (by default a host follows none, and its window
  is as it was), `changes::compare`, `MemoryHost::set_changes`.
- A finished document becomes tasks. After Done the window shows them with their order, sources, decisions,
  instructions and dependencies; the person edits, merges, removes or leaves them out, and creates them in a CM
  project, a GitHub repository or a Markdown file. Only the person's press creates. A repository others can read
  asks once more, with the exact words. In Russian, English and Ukrainian.
- A step is an item of a list in a block of `.what`, `#steps`, `#step…`, `.steps` or `.step`, or such a block with
  no list. Dependencies come from `depends_on` alone.
- What was created keeps its link after a restart. A failure holds only what depends on it, the next press sends the
  rest, and a lost answer is looked up at the destination before anything goes again: no task is made twice.
- `folio tasks FILE` opens the preview of a finished document; `--json` prints it and only reads, also in a build
  with no window. No option creates a task.
- `folio review` ends at Done at once with the result, as before, while its window stays with the tasks until the
  person leaves them. The window is a process of its own now; it closes with a signal to `review`.
- folio-core: `tasks` (`Preview`, `Edits`, `Edit`, `Record`, `Approval`). folio-ui: `Host::tasks` with `TaskDesk`
  and `TaskWork`, none by default: the window of such a host is as it was, and closes at Done. `run_tasks`,
  `Window::{with_tasks_open, open_tasks, close_tasks, task_preview}`, `MemoryHost::with_tasks`.
- The person can call the agent back from the window when it is silent or gone: on the line above Done
  and at a question that waits. The agent binds the document once with `folio agent bind FILE
  claude|codex|other --conversation ID --access read|edit`; folio starts it again in that very
  conversation, with no shell, terminal or second window. `folio agent unbind`, `folio agent binding`.
- Before the first start the window shows the program, the folder and the rights, and asks; it asks again
  when any of them changes, and about a new conversation apart. A limit folio cannot keep refuses the call.
  The binding and the consent are the user's own files, outside of the document. Codex in its sandbox may also
  write what folio keeps of this one document, or it could not answer.
- The window shows the run and stops it. Closing the window lets the answer finish. The run ends when
  nothing waits, or after two idle minutes with a window open. Each way to fail says what to do.
- When a call finds that the conditions or the conversation changed meanwhile, the window shows what is true now:
  the new conditions, a new conversation, or why nothing can be started. It no longer asks for a new
  conversation again and again when one is known.
- A called agent that answers and exits at once is not reported as failed: what came of it is read from the
  document after its end, and a document that is half saved at that moment is read again.
- While a called agent answers, `wait`, `review` and the writes of another agent are refused (exit 4);
  `review` ends with a last line `taken`. Copying the request by hand is as it was.
- folio-ui: `Host::calling`, `call_agent`, `stop_agent` with `Calling`, `Call`, `CallError`; by default a
  host calls nobody and its window is as it was. `MemoryHost::{set_calling, answer_calls, calls, stops}`.
- The parts of a decision (its question, the labels and texts of the options, the own answer, the
  reason) are Markdown in the window, in the page's body text, and words of each can be asked about.
  One click chooses an option; a drag or a double click selects words and chooses nothing; the
  saved own answer opens by «Edit». A selection over two parts says to select inside one.
- Such a question keeps its part (`part=`) and the option's persistent id (`option=o0001`, written to
  the option as `{#o0001}` with the first question on it). It is found in that part only; when the
  words are gone or doubled there, it says so. It is checked against the file when it is sent, and
  a refused question keeps its text. Old files open unchanged.
- `pending` and the events about messages have `part`, `option` and `part_text`, also of an option nobody
  chose; the result names the `part` too. New: `folio ask FILE BLOCK --part PART [--option O]`.
- Options, `own:`, the question and the reason keep all their lines: nested lists, blank lines,
  tables. Before, an option ended at a blank line, and a nested task item was an option.
- Blank lines between the options, or a thread there, no longer end the list: the third option and the ones
  after it, and `- own:`, stay in the decision.
- folio-core: `PartKind`, `Part`, `OptionId`, `Anchor::part`, `DecisionOption::id`, `Block::resolve`, ops
  `AskPart` and `ReanchorPart`. folio-ui: `Host::decision_parts` (off by default: a host that says
  nothing has the page it had), `MemoryHost::with_decision_parts`. folio-cm refuses to convert a
  thread on a part instead of losing it.
- The person can give an instruction, not only ask: a message has a kind, `question` (the default, always
  stored) or `instruction`. An instruction stays open through answers, suggestions and a closed thread
  until the agent reports on it or the person takes it back, and Done does not lose it.
- `folio ask|reply --instruction`, `folio kind FILE MSG question|instruction`, `folio report FILE --to MSG
  --activation N [--not-performed] TEXT`. A report on a withdrawn or an earlier activation is exit 5.
- `pending`, `wait` and `review` give open instructions with `kind`, `state` and `activation`, also from a
  closed thread and from before the cursor (`"again": true`). New events: `instruction`, `kind_changed`,
  `withdrawn`.
- The result (`folio result`, the `done` event, the last line of `review`) has `instructions` with their
  states, reports and history, and `inherited`: messages of older files with no kind that nobody answered.
  `remaining` marks the work still to do.
- In the window: one press or ⌘⇧I changes the kind of the message being written or of a sent one; the
  states and reports show under it, also in a closed thread; the number of open instructions stands on a
  folded thread and beside «Done». In Russian, English and Ukrainian.
- The file has `kind=`, `state.N=` and `report.N=` on the id line of a message. A file without them reads
  as before, and no edit gives a kind to an old message.
- A kind or a state changed in two places at once is a clash: both versions stay, one in the conflict file.
- folio-core: `MessageKind`, `Activation`, `Report`, ops `SetKind` and `Report`, `kind` in `Ask` and `Reply`,
  `kind` and `activations` in `Message`, `instructions` and `inherited` in `Outcome`. folio-ui:
  `Host::instructions` (false by default: the window of such a host is as it was),
  `MemoryHost::with_instructions`, `Composer::kind`. CM's JSON is the same.
- What you type and do not send stays: a question, a reply, an own answer, an edit of a block. It is kept
  at each edit in the document's folder among folio's own files, so it is there after Esc, in a new window and after
  folio was killed. A row under the block opens it again or drops it; when its block or thread is gone,
  the words stand on top of the page with what the place said. No command and no event shows it. An
  unsent instruction comes back as an instruction.
- Selected words can be copied: the question that opens at a selection takes neither the selection nor
  the focus (click its field or press Tab to write). Before, ⌘C copied nothing.
- A selection goes over several blocks, and ⌘C copies all of it. Before, it stopped at the end of the
  first block and a question on that block opened.
- Esc closes a question, an edit and an own answer, as it should have: it only took the focus away. Where
  the host does not keep the words, Esc closes only a field with nothing typed.
- folio-ui: `Host::{unfinished, keep_unfinished, discard_unfinished}` with `Unfinished` and `Place`; by
  default a host keeps none, and its window shows nothing new. `Window::close_ask`,
  `MemoryHost::{with_unfinished, break_unfinished}`.
- The window says what the agent does with each choice: waiting, seen, rewriting with the blocks,
  complete. `folio working FILE --block ID --event N [--rewrite BLOCK]... [--complete] [--note TEXT]`
  says it; the event must be the current `pick` of the decision, and a block must depend on it.
  `--complete` with no edit frees the blocks marked `rewrite` for that choice alone.
- Every choice of the person is its own `pick` event with the blocks it asks to rewrite; before, a
  confirmed proposal was `edited`, and the window did not send one for a decision that does not wait.
  An unfinished choice comes again after `review` or `wait` starts again (`"again": true`).
- One line in the window says whether the agent listens: connected, waiting for its word, working,
  busy with something else, silent for two minutes although a program polls, or stopped. The last
  two have a button that copies a request to the agent. In Russian, English and Ukrainian.
- The status file keeps apart the heartbeat of a reader, what was printed, what the agent
  acknowledged, its work and what it finished; writers change it under the document's lock.
  `last_seen` of 0.1.0 is read as a heartbeat only, and `folio working` writes no heartbeat.
- `folio review` that gets SIGTERM, SIGINT or SIGHUP, or whose reader is gone, ends in order and the
  window says so at once.
- A block that waits for a rewrite says so, and «being rewritten» only while the agent rewrites it.
- An own answer takes the `[x]` from the option it replaced, and an option takes it back: before, the
  file had two. Files with two still read, with the own answer.
- A choice that marks a block edited by hand at that moment keeps both; before, it was a clash, and
  the choice was written with no event.
- folio-core: op `Settle`. folio-ui: `Host::document_path` (without it the window has no line about
  the agent, as in CM), `AgentStatus` with `since`, `stopped`, `active`, `asked` and `picks`,
  `status::{line, step}`, `MemoryHost::{set_agent, with_document_path}`.
- A host gives the page its look: `Host::restyle` takes folio's own `Look` in the theme, mode and
  size of now and changes what it wants. New in it, `Look::page` (`folio_look::Page`): the text
  styles (page, section and block titles, body, small, notes), the surface and border of a
  decision, its chosen option, a thread, a suggestion and the TL;DR, the spacing, and the colours
  of a choice and of the main button, apart from `Look::holds` (what waits for the person). A
  host that gives nothing has the page as it was, and so does folio's own window.
  `MemoryHost::set_restyle` for tests.
- Ways through a long document. An outline (⇧⌘O) beside the text, or over it in a narrow window, with
  the place being read, what waits and what is new. A search (⌘F) in the words of the document,
  its threads and suggestions. ⇧⌘J goes to the next decision, new answer or suggestion that waits.
  ⌘/ lists the keys.
- Done that something holds is not a dead button any more: it, ⌘D and each line of what holds it
  lead to the place. It still finishes nothing until everything is answered.
- folio-ui: `Host::{outline, search, attention}` turn these on; all are off by default, and a host
  without them has the window as it was. `MemoryHost::{with_navigation, set_document}` for tests.

## 0.1.0

The first public release.

- Install with Homebrew or `install.sh`; prebuilt for macOS and Linux, arm64 and x86_64.
- The window takes the system's language (English when folio does not speak it); before, it
  was Russian where CM.app is not installed.
- `folio completions SHELL`.
- Building needs Rust 1.99, as Rune does (`rust-version` said 1.89).
- folio-ui: a question on a whole block scrolls the page to its form, when it opens below what
  the window shows.
- folio has an icon (selected words between two lines of text): the Dock and the app switcher
  show it while its window is open. A host with parts (CM.app) keeps its own icon.
- folio-ui: the composer of a question stays inside the window: on words at the right edge it
  moves left, and at the bottom it opens above them.
- Rune moves to 8cde66d5 (the rev CM's weekly update pins) in folio-look and folio-ui. No new
  rune-kit features: the widgets rune moved behind opt-in features (#9757) are ones folio does
  not use. The window draws the same.
- folio's agent skill is one file, `skills/folio/SKILL.md` (front matter `name: folio` and a
  description of when to use it), built into the binary; `folio skill` prints exactly it. The
  text now says when to take folio (a plan or decisions the person should read, or when asked
  to open or discuss a document; not for a yes/no, code review or runs with no person), keeps
  the window and the events apart (`folio open` in the background, `folio review --no-window
  --json` under Monitor, re-armed with `--resume`), and lists what the agent never does.
- `folio agent install claude|codex [--global] [--json]`: writes the skill to
  `.claude/skills/folio/SKILL.md` or `.agents/skills/folio/SKILL.md` in the project (the nearest
  folder up with `.git` or `.jj`, else the current folder), or to `$CLAUDE_CONFIG_DIR` (else
  `~/.claude`) and `~/.agents` with `--global`; only when the file differs. `folio agent
  uninstall` removes the folder only when its SKILL.md is folio's.

- The window speaks English and Ukrainian too: `Lang::En`, `Lang::Uk`, chosen by CM's language setting (`Lang::of_code`), Russian for an unknown code.

- folio-ui: a host's own parts without tree surgery: the `Parts` trait (`header`, `after_tldr`,
  `side`, `under_block`, `action`, `done_line`, `overlay`, `on_key`, `open_link`, `start`,
  `poll`, each with a default that adds nothing), `Window::with_parts`, `run_with_parts`,
  `scroll_to(tx, block)` and `block_key`; `Look` is exported. With no parts the window keeps its
  keyed parts (a snapshot of the key tree taken before the change).
- folio-ui: edit a text block in place (double click; ⌘Enter or «Сохранить ⌘↵», Esc or «Отмена»)
  as Op Edit on the version it opened on; a stale base keeps the typed words, shows the block's
  new words, and the next save writes over them. `Window::open_editor`, `save_editor`,
  `close_editor`, `op_result`.
- folio-ui: an own answer in a decision: the «Свой вариант…» row opens a field that sends Op Own on
  the decision's version; the own answer shows checked in that row.
- folio-ui: links in the words: `path:line` and a path in backticks (CM's files#04 rule, `links`:
  `FileRef`, `Link`, `find`, `code_place`) found by rune's Markdown without changing the source;
  a press goes to `Parts::open_link`, else a written link opens in the browser and a place opens
  with the system's opener from the new `Host::files_root` (`MemoryHost::with_files_root`).
- folio: the file host's `files_root` is the nearest folder up with `.git` or `.jj`, else the
  document's folder.

- folio-look: CM.app's theme system as a crate (ported from `cm-app`: `theme.rs`,
  `theme_import.rs`, `theme_mode.rs`, `theme_size.rs`, the read and write of `look_state.rs`):
  13 built-in themes, light and dark, with their names in Russian, English and Ukrainian; CM
  token, VS Code and base16 theme files; Mode (system, light, dark, inverted); text sizes 13, 15,
  17, 20; the Kit of (theme, dark, size); CM's saved look and the path of its prefs
  (`io.bobuk.cm/prefs.json` in rune's config folder), read without writing.
- folio-ui: draws with CM's look and its Draft window's styling; `Options::look` (`LookChoice`:
  theme, mode, size over CM's; default follows CM); `Host::look`, which the window follows live;
  `MemoryHost::set_look`; `run_with_args`; `sample::cm_draft` (CM's fake Draft) and the demo's
  `FOLIO_THEME`, `FOLIO_MODE`, `FOLIO_SIZE`, `FOLIO_SAMPLE=cm`.
- folio: the window follows CM.app's look from CM's prefs and restyles when the person changes it
  in CM's Settings; `folio open --theme ID|FILE --mode light|dark|system|inverted --size N`.

- folio-core: the model (document, blocks, decisions with a person's confirmation, threads,
  messages, suggestions, anchors that resolve to whole block, resolved, ambiguous or
  orphaned), ids (`t` + 4 base32, `<thread>.<n>`, `s` + 4), content versions (128-bit
  SHA-256 prefix) and the revision counter.
- folio-core: `apply(&Document, Op, &Policy) -> Result<Changes>`, pure, with preconditions on
  every op; errors with the exit codes of SPEC §5.
- folio-core: readiness by policy (standalone allows open threads at Done, CM does not) and
  the immutable outcome.
- folio-cm: CM's Draft JSON ↔ folio-core losslessly, CM's op kinds, Accept, Undo, Back,
  the question reopen and the repair, the Spec from the outcome, op-log replay, and the
  compatibility suite.
- folio-ui: the window of one document on Rune (SPEC §7): Markdown block by block, decisions as
  option rows, threads under their blocks (closed ones folded), a question on a selection anchored
  on the block's source characters, a reply field per thread, suggestions as a word diff with
  Accept/Reject (disabled with the reason), the agent's live status per thread, margin marks for
  what is new, Done with what holds it; ⌘Enter, ⌘W, ⌘D; light and dark (rune-theme-opencode);
  Russian words in one table. The `Host` trait (snapshot, apply, watch), `MemoryHost`, and
  `examples/demo.rs`.
- folio-core `markdown`: the file format of SPEC §3 parsed into the document and a span map,
  printed back by rewriting only the lines of the parts that changed (`print(parse(s)) == s`
  for any input; CRLF, a BOM, no final newline, YAML comments, unknown attributes and Unicode
  stay). Blocks from headings with `{#id}`, threads in `q>`/`a>`/`s>` lines with id lines
  (anchors as `«quote» ctx="…|…|…" at=N`, `closed`, `re=`), suggestions with base and status,
  decisions as task lists (`[x]`, `{rec}`, short labels before `)` or `{label=…}`,
  `- own:`), heading attributes for state (`.goal`…, `.decision`, `.product`, `.rewrite`,
  `waits=`, `by=person@<version>`/`by=agent`, `depends_on=`, `author=`), the TL;DR in front
  matter; `\q>` escapes; extensions only outside code. Messages typed with no id line get
  the next id and have it written at the next write. Diagnostics with line numbers. A write
  checks that the file reads back as the document. The anchor fallback: a quote not in the
  source is looked for as drawn, markup skipped.
- folio (the binary): `new`, `fmt [--dry-run] [--ids]`, `show [--json]`, `check`, `open`,
  `ask`, `reply`, `answer`, `suggest`, `revise`, `add`, `pick`, `accept`, `reject`, `close`,
  `reopen`, `done`, `result [--json]`, `pending [--json]`, `wait`, `review`, `working`,
  `skill`; exit codes of SPEC §5.
- folio: the file host: a lock on `<file>.lock`, preconditions on every op, temp file, fsync
  and rename; `.folio/<name>.base` and a three-way merge with a plain editor's changes by
  blocks, threads and messages (a clash keeps the file's part and puts folio's version into
  `.folio/<name>.conflict-<time>.md`; an old copy saved over the file is noticed and the lost
  part kept there); the event log `.folio/<name>.events`; the agent's status in
  `.folio/<name>.status.json`; `new` adds `.folio/` to the repository's `.gitignore`.
- folio: the window over a file (`folio open`, `folio review`): `folio_ui::Host` on the file
  host, watching the file and its `.folio/` folder.
- The two-way scenario of SPEC §6 (question, answer, pick, rewrite, Accept) on a file and on
  CM's Draft, equal after every step.
