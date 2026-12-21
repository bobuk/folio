#!/bin/sh
# Install folio into ${PREFIX:-$HOME/.local}/bin.
#
#   curl -fsSL https://raw.githubusercontent.com/bobuk/folio/main/install.sh | sh
#   ./install.sh                    # the latest release, its SHA-256 checked
#   ./install.sh --version 0.1.0    # that release
#   ./install.sh --from-source      # build this checkout (needs Rust)
#   PREFIX=/opt/folio ./install.sh  # -> /opt/folio/bin/folio
#
# Prebuilt: macOS and Linux with glibc, arm64 and x86_64.
set -eu

REPO="https://github.com/bobuk/folio"
# where the release's files are: <base>/v<version>/<file>
DOWNLOADS="${FOLIO_DOWNLOADS:-$REPO/releases/download}"
PREFIX="${PREFIX:-$HOME/.local}"

say() { printf '%s\n' "$*"; }
die() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
}
need() { command -v "$1" >/dev/null 2>&1 || die "$1 is not installed"; }

usage() {
    cat <<'EOF'
usage: install.sh [--version VERSION] [--from-source]

Installs folio into ${PREFIX:-$HOME/.local}/bin: the latest release, or VERSION.
--from-source builds the checkout install.sh is in (needs Rust).
EOF
}

target() {
    case "$(uname -s)" in
        Darwin) os=apple-darwin ;;
        Linux)
            os=unknown-linux-gnu
            if ldd --version 2>&1 | grep -qi musl; then
                die "no prebuilt folio for musl: clone $REPO and run ./install.sh --from-source"
            fi
            ;;
        *) die "no prebuilt folio for $(uname -s): clone $REPO and run ./install.sh --from-source" ;;
    esac
    case "$(uname -m)" in
        arm64 | aarch64) arch=aarch64 ;;
        x86_64 | amd64) arch=x86_64 ;;
        *) die "no prebuilt folio for $(uname -m): clone $REPO and run ./install.sh --from-source" ;;
    esac
    say "$arch-$os"
}

latest() {
    # /releases/latest redirects to /releases/tag/v<version>
    url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$REPO/releases/latest") ||
        die "cannot reach $REPO/releases"
    case "$url" in
        */tag/v*) say "${url##*/tag/v}" ;;
        *) die "$REPO has no release yet: clone it and run ./install.sh --from-source" ;;
    esac
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

download() {
    need curl
    need tar
    t=$(target)
    [ -n "$VERSION" ] || VERSION=$(latest)
    name="folio-v$VERSION-$t"
    url="$DOWNLOADS/v$VERSION/$name.tar.gz"
    say "downloading folio $VERSION ($t)"
    curl -fsSL -o "$WORK/folio.tar.gz" "$url" || die "cannot download $url"
    curl -fsSL -o "$WORK/folio.sha256" "$url.sha256" || die "cannot download $url.sha256"
    want=$(cut -d ' ' -f 1 <"$WORK/folio.sha256")
    got=$(sha256 "$WORK/folio.tar.gz")
    [ -n "$want" ] && [ "$want" = "$got" ] || die "wrong SHA-256 of $url: $got, expected $want"
    tar -xzf "$WORK/folio.tar.gz" -C "$WORK"
    BUILT="$WORK/$name/folio"
    [ -f "$BUILT" ] || die "$url has no folio in it"
}

build() {
    command -v cargo >/dev/null 2>&1 || die "cargo is not installed: get Rust from https://rustup.rs"
    src=$(cd "$(dirname "$0")" && pwd)
    [ -f "$src/crates/folio/Cargo.toml" ] || die "--from-source works in a checkout: git clone $REPO"
    say "building folio in $src"
    cargo build --release --locked -p folio --manifest-path "$src/Cargo.toml"
    BUILT="${CARGO_TARGET_DIR:-$src/target}/release/folio"
    [ -f "$BUILT" ] || die "the build finished but $BUILT is missing"
}

main() {
    VERSION=""
    SOURCE=0
    while [ $# -gt 0 ]; do
        case "$1" in
            --version)
                [ $# -ge 2 ] || die "--version needs a version"
                VERSION="${2#v}"
                shift
                ;;
            --from-source) SOURCE=1 ;;
            -h | --help)
                usage
                exit 0
                ;;
            *)
                usage >&2
                exit 2
                ;;
        esac
        shift
    done

    WORK=$(mktemp -d "${TMPDIR:-/tmp}/folio-install.XXXXXX")
    trap 'rm -rf "$WORK"' EXIT
    if [ "$SOURCE" = 1 ]; then build; else download; fi

    bin="$PREFIX/bin"
    mkdir -p "$bin"
    # a new file renamed over the old one: a running folio keeps its own
    cp "$BUILT" "$bin/.folio.tmp.$$"
    chmod 755 "$bin/.folio.tmp.$$"
    mv -f "$bin/.folio.tmp.$$" "$bin/folio"
    say "installed $bin/folio ($("$bin/folio" --version))"
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) say "$bin is not on your PATH: add  export PATH=\"$bin:\$PATH\"  to your shell's profile" ;;
    esac
    say "next: folio agent install claude --global   # or codex: teaches your agent to use folio"
}

# All of the script is read before it runs, so a cut download does nothing.
main "$@"
