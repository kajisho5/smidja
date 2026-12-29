#!/bin/bash
# Add a detached signature only after verifying both packages with a trusted
# local compiler output and a public key supplied independently of the site.
set -euo pipefail
test "$#" = 3 || { echo 'Usage: release/sign.sh SITE SIGNING_KEY TRUSTED.pub' >&2; exit 2; }
site=$(realpath "$1")
key=$(realpath "$2")
pub=$(realpath "$3")
[[ "$key" != "$site/"* && "$pub" != "$site/"* ]] || { echo 'Keep keys outside the site' >&2; exit 1; }
cd "$(dirname "$0")/.."
exe=$(realpath "${CARGO_TARGET_DIR:-target}/release/smidja")
version=$("$exe" --version | cut -d' ' -f2)
cd "$site"
test ! -e release.json.sig
test ! -L release.json.sig
test -f dependencies.json
grep -q 'id="signature"' index.html
files=("smidja_${version}_amd64.deb" "SMIDJA-Linux-x86_64-$version.tar.gz")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
install -m644 release.json "$tmp/release.json"
sha256sum "${files[@]}" | cmp - SHA256SUMS
for pkg in "${files[@]}"; do
    "$exe" update-check "$tmp/release.json" "$pkg" | grep -F '"status":"same_version"'
done
ssh-keygen -Y sign -n smidja-release -f "$key" "$tmp/release.json"
for pkg in "${files[@]}"; do
    "$exe" update-verify "$tmp/release.json" "$tmp/release.json.sig" "$pub" "$pkg"
done
cmp release.json "$tmp/release.json"
install -m644 "$tmp/release.json.sig" release.json.sig
sed -i 's|<p id="signature">.*</p>|<p id="signature">署名付きです。<a href="release.json.sig" download>署名ファイル</a>と、別の信頼できる経路で確認した公開鍵を使ってください。操作ガイド64節に検証手順があります。</p>|;s|smidja update-check release.json smidja_|smidja update-verify release.json release.json.sig trusted.pub smidja_|;s|0.29.0以降は保存先|0.30.0以降は保存先|;s|<code>package_verified: true</code>|<code>signature_verified: true</code> と <code>package_verified: true</code>|' index.html
