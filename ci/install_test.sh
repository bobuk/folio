#!/bin/sh
# install.sh against a pretend release in a folder: no network, its own temp folder.
set -eu
cd "$(dirname "$0")/.."
T=$(mktemp -d "${TMPDIR:-/tmp}/folio-install-test.XXXXXX")
trap 'rm -rf "$T"' EXIT
fail() { echo "install_test: $*" >&2; exit 1; }

case "$(uname -s)" in Darwin) os=apple-darwin ;; *) os=unknown-linux-gnu ;; esac
case "$(uname -m)" in arm64 | aarch64) arch=aarch64 ;; *) arch=x86_64 ;; esac
name="folio-v9.9.9-$arch-$os"
mkdir -p "$T/v9.9.9/$name"
printf '#!/bin/sh\necho folio 9.9.9\n' >"$T/v9.9.9/$name/folio"
tar -C "$T/v9.9.9" -czf "$T/v9.9.9/$name.tar.gz" "$name"
(cd "$T/v9.9.9" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } >"$name.tar.gz.sha256")
run() { FOLIO_DOWNLOADS="file://$T" PREFIX="$T/prefix" sh ./install.sh "$@" >"$T/out" 2>&1; }

run --version v9.9.9 || fail "a good release was not installed: $(cat "$T/out")"
[ "$("$T/prefix/bin/folio")" = "folio 9.9.9" ] || fail "another folio was installed"

rm "$T/prefix/bin/folio"
echo "0000  $name.tar.gz" >"$T/v9.9.9/$name.tar.gz.sha256"
! run --version 9.9.9 || fail "an archive with a wrong SHA-256 was installed"
grep -q 'wrong SHA-256' "$T/out" || fail "no word about the SHA-256: $(cat "$T/out")"
[ ! -e "$T/prefix/bin/folio" ] || fail "a refused archive left a folio"

! run --version 1.2.3 || fail "a missing release was installed"
! run --nonsense || fail "an unknown flag was taken"
echo "install_test: ok"
