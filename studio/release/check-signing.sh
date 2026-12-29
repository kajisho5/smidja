#!/bin/bash
# Throwaway test identity. Never modify the input candidate or export the key.
set -euo pipefail
site=$(realpath "${1:?pass an unsigned site directory}")
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
ssh-keygen -q -t ed25519 -C "ephemeral SMIDJA test" -N '' -f "$tmp/test"
cp -R "$site" "$tmp/sample"
sign() {
    release/sign.sh "$tmp/sample" "$tmp/test" "$tmp/test.pub"
}
deb=("$tmp/sample/"*.deb)
printf 'change' >> "$deb"
if sign >/dev/null 2>&1; then echo 'signed a changed package' >&2; exit 1; fi
test ! -e "$tmp/sample/release.json.sig"
cp "$site/$(basename "$deb")" "$deb"
sign
test -s "$tmp/sample/release.json.sig"
grep -q 'href="release.json.sig"' "$tmp/sample/index.html"
grep -q 'smidja update-verify' "$tmp/sample/index.html"
if sign >/dev/null 2>&1; then echo 'replaced an existing signature' >&2; exit 1; fi
echo "Offline signature test OK"
