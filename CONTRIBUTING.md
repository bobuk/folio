# Contributing

Bugs and ideas are welcome as issues. For a larger change open an issue first, so we agree on
the shape before you write it.

## Build and check

You need Rust 1.99 or newer. On Linux the window also needs headers:
`sudo apt-get install libxkbcommon-dev libwayland-dev`.

```sh
cargo run -p folio -- open docs/example.md
cargo run -p folio-ui --example demo     # a pretend agent answers your questions
cargo run -p folio-ui --example demo -- --motion     # what moves in the window, scene by scene (SPEC §7.2)

cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/test_changed.py    # the tests closest to your change; CI runs every test
sh ci/install_test.sh                    # when you change install.sh
```

The first build takes a few minutes: it compiles [Rune](https://github.com/anomalyco/rune),
the UI framework.

## Where things are

| Crate | What it is |
|---|---|
| `folio-core` | The document, its operations, the Markdown format. No GUI, no IO |
| `folio` | The command line, the file host, the window over a file |
| `folio-ui` | The window; reads no files, talks to a host |
| `folio-look` | Themes |
| `folio-cm` | An adapter for CM, the author's task board, and its compatibility tests |

[SPEC.md](SPEC.md) is the design: read the part you change. [AGENTS.md](AGENTS.md) has the
rules for code and tests; they hold for people too. Its section on spruce is how the
maintainer works: send an ordinary pull request.

## Pull requests

- One change per pull request, with a test that fails without it.
- Add a line under `## Unreleased` in [CHANGELOG.md](CHANGELOG.md) when users will notice it.
- Changed the look of the window? Make its pictures again:
  ```sh
  for t in light dark; do
    cargo run -p folio --example snapshot -- docs/example.md --size 900x960 --theme $t --snap docs/window-$t.png
  done
  cargo run -p folio --example snapshot -- docs/example.md --share --size 900x860 --theme light --snap docs/share.png
  ```
- The test `relay_transport` builds blindrelay's server and installs its npm client, so it needs Node 22 or
  newer with `npm`, and the network the first time.
- The test `phone` uses the page of `web/` in Chromium and WebKit, and needs Node 24 or newer. It gets the browsers
  and, on Linux with `apt`, the libraries of WebKit by itself the first time; a browser that does not start fails it
  ([more](docs/phone.md#working-on-the-page)).
- A new language for the window is a new table in `crates/folio-ui/src/texts/`.

Contributions are under the [MIT licence](LICENSE), as the project is.
