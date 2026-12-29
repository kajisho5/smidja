#!/bin/bash
# Check a trusted build locally, without installing files in the host OS.
set -euo pipefail
site=$(realpath "${1:?pass a site directory}")
source_root=$(realpath "$(dirname "$0")/../..")
cd "$site"
sha256sum --check SHA256SUMS
deb=(smidja_*_amd64.deb)
test "${#deb[@]}" = 1
version=$(dpkg-deb -f "$deb" Version)
test "$(dpkg-deb -f "$deb" Package)" = smidja
archive="SMIDJA-Linux-x86_64-$version.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
dpkg-deb -x "$deb" "$tmp/installed"
desktop-file-validate "$tmp/installed/usr/share/applications/smidja.desktop"
app="$tmp/installed/usr/bin/smidja"
test "$("$app" --version)" = "SMIDJA $version"
for prefix in "$HOME/" "$source_root/"; do
    if LC_ALL=C grep -Fqa -- "$prefix" "$app" "$tmp/installed/usr/lib/smidja/FX/"*.clap; then echo "build path leaked into package" >&2; exit 1; fi
done
"$app" update-check release.json "$deb"
"$app" update-check release.json "$archive"
"$app" doctor
"$app" bug-report "$tmp/issue.md"
test -s "$tmp/issue.md"
tar -xzf "$archive" -C "$tmp"
cd "$tmp/SMIDJA-$version"
cmp smidja "$app"
./smidja mix-proof Example/disk-fx.json "$tmp/proof.json" Example/proof.json FX/*.clap
export HOME="$tmp/test home" SDL_AUDIODRIVER=dummy SDL_VIDEODRIVER=dummy
timeout 2 ./Start || test "$?" -eq 124
test -d "$HOME/Music/SMIDJA"
if [ -e "$site/dependencies.json" ]; then
    cmp Licenses/dependencies.json "$site/dependencies.json"
    diff -qr Licenses "$tmp/installed/usr/lib/smidja/Licenses"
    test -s Licenses/volund-fx/third_party/geist/OFL.txt
    test -s Licenses/volund-fx/NOTICE
    ./smidja mix-proof Example/tempo.json "$tmp/tempo.json" Example/tempo.proof.json
    ./smidja mix Example/disk-fx.json "$tmp/audition.wav" FX/*.clap
    cmp "$tmp/audition.wav" "$site/listen/mix.wav"
fi
echo "Verified SMIDJA $version"
