# Releasing

1. In a task: set the version in `Cargo.toml` (`[workspace.package]` and `folio-core` in
   `[workspace.dependencies]`), run `cargo update --workspace`, and in `CHANGELOG.md` put
   `## <version>` under `## Unreleased`. Land it on `main`; wait for a green `ci`.
2. Tag that commit:
   ```sh
   git fetch origin && git tag v<version> origin/main && git push origin v<version>
   ```
   The `release` workflow builds folio for macOS and Linux (arm64, x86_64) and makes the GitHub
   release: archives, SHA-256 sums, licences of what is inside, the changelog section as notes.
   It refuses a tag that is not the version in `Cargo.toml`.
3. Update Homebrew: `scripts/homebrew.sh --publish` writes `Formula/folio.rb` into
   `bobuk-io/homebrew-tap` with your `gh` login. Change the formula in
   `packaging/homebrew/folio.rb.in`, never in the tap.
4. Try both:
   ```sh
   curl -fsSL https://raw.githubusercontent.com/bobuk/folio/main/install.sh | PREFIX=$(mktemp -d) sh
   brew install bobuk-io/tap/folio
   ```

folio is not on crates.io: Rune is a git dependency, and crates.io takes none.
