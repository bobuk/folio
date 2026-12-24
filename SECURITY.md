# Security

Please report a vulnerability privately: **Security → Report a vulnerability** in this
repository on GitHub. Do not open a public issue for it. Fixes go into the latest release.

What folio does with your data:

- It works on local files and makes no network connections of its own.
- A folio file holds the whole discussion, questions included. What folio keeps of it (its event
  log, earlier versions, what you typed and did not send) is in
  [one folder of yours](docs/format.md#folios-own-files), never in a repository, and stays there
  when you delete the file. folio changes no `.gitignore`: whether to commit the file itself is
  your decision.
- folio starts a coding agent only when you press «Call the agent» and have allowed the program, the
  folder and its rights for that document. No document can start one. What a called agent can read
  goes to its service, secrets included: see
  [what you allow](docs/commands.md#what-the-person-allows).
- What you ask in the window is read by the coding agent that listens to the file, and goes
  wherever that agent sends its context.
- Links and `path:line` references in a document open only when you click them. Treat a
  document from someone else as you would any other file from them.
