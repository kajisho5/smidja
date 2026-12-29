#!/bin/bash
# Use the reviewed support files and CLAPs from an unpacked portable release.
# Never package the user's working directory wholesale.
set -euo pipefail
umask 022
if [ "$#" != 3 ]; then
    echo 'Usage: release/build.sh TRUSTED_PORTABLE_ASSETS REVIEWED_PLAYER_DIR NEW_SITE_DIR' >&2
    exit 2
fi
assets=$(realpath "$1")
demo=$(realpath "$2")
out=$(realpath -m "$3")
cd "$(dirname "$0")/.."
test ! -e "$out"
test "$(uname -sm)" = 'Linux x86_64'
desktop-file-validate release/smidja.desktop
export RUSTC_WRAPPER=sccache LC_ALL=C TZ=UTC
: "${SOURCE_DATE_EPOCH:=$(git log -1 --format=%ct)}"
[[ "$SOURCE_DATE_EPOCH" =~ ^[0-9]+$ ]]
export SOURCE_DATE_EPOCH
cargo build --release --locked --features desktop
exe=$(realpath "${CARGO_TARGET_DIR:-target}/release/smidja")
version=$("$exe" --version | cut -d' ' -f2)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
base="SMIDJA-$version"
tarball="SMIDJA-Linux-x86_64-$version.tar.gz"
deb="smidja_${version}_amd64.deb"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
root="$tmp/debian"
app="$root/usr/lib/smidja"
site="$tmp/site"
portable="$tmp/$base"
mkdir -p "$app/FX" "$root/DEBIAN" "$root/usr/bin" "$site/listen" "$portable"
install -m755 "$exe" ShareWeb "$app/"
install -m644 README.md "$app/Manual.md"
for plugin in 'SMIDJA Compressor.clap' 'SMIDJA EQ.clap';do
    install -m755 "$assets/FX/$plugin" "$app/FX/"
done
test -f "$assets/Licenses/NOTICE" || test -f "$assets/Licenses/volund-fx/NOTICE"
cp -R "$assets/Licenses" "$app/"
test -z "$(find "$app" -type l -print -quit)"
find "$app/Licenses" -type d -exec chmod 755 {} +
find "$app/Licenses" -type f -exec chmod 644 {} +
ln -s ../lib/smidja/smidja "$root/usr/bin/smidja"
install -Dm644 release/smidja.desktop "$root/usr/share/applications/smidja.desktop"
install -Dm644 release/site/smidja.svg "$root/usr/share/icons/hicolor/scalable/apps/smidja.svg"
cat > "$root/DEBIAN/control" <<END
Package: smidja
Version: $version
Section: sound
Priority: optional
Architecture: amd64
Maintainer: SMIDJA project <kajisho5@users.noreply.github.com>
Depends: libc6 (>= 2.39), libgcc-s1, libsdl2-2.0-0
Suggests: ffmpeg, pipewire-bin, liblilv-0-0, openssh-client
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Homepage: https://github.com/kajisho5/smidja
Description: SMIDJA desktop audio workstation and command-line tools
 Record, mix and edit audio and MIDI, and create static listening pages.
 Development build for Linux x86-64.
END
find "$root" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group --build "$root" "$site/$deb"
cp -R "$app/." "$portable/"
install -m755 release/Start "$portable/"
for extras in Example ScoreReview; do
    cp -R "$assets/$extras" "$portable/"
done
test -z "$(find "$portable" -type l -print -quit)"
for name in Demo AudioDemo PracticeDemo DiskDemo DiskFXDemo ExpressionDemo ItemsDemo LanesDemo RegionDemo ScoreDemo;do
    install -m755 "$assets/$name" "$portable/"
done
# Legacy classroom supplements are optional. Never copy a user's entire folder.
if test -f "$assets/audit.html"; then
    install -m644 "$assets"/{audit.html,reaper-actions.csv,reaper-gaps.csv} "$portable/"
else
    install -m644 ../docs/{reaper.md,reaper-actions.csv,reaper-gaps.csv} "$portable/"
fi
cat > "$portable/README.txt" <<END
SMIDJA $version   /   Linux x86-64 開発版
glibc 2.39以上、SDL2ランタイムが必要です。
./Start で起動。Dでデモを開き、Spaceで再生、Sで保存、EでWAV出力。
新規セッションはホームの Music/SMIDJA に作ります。F1で操作案内、起動画面のF8で報告下書き。
機材と保存の詳細は Manual.md 63節を参照してください。
END
"$exe" mix-proof "$portable/Example/disk-fx.json" "$tmp/result.json" "$portable/Example/proof.json" "$app"/FX/*.clap
find "$portable" -type d -exec chmod 755 {} +
find "$portable/Example" "$portable/ScoreReview" -type f -exec chmod 644 {} +
tar --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --sort=name -czf "$site/$tarball" -C "$tmp" "$base"
install -m644 release/site/* "$site/"
sccache rustc --edition=2024 release/landscape.rs -o "$tmp/landscape"
"$tmp/landscape" > "$site/landscape.svg"
install -m644 README.md "$site/Manual.md"
install -m644 "$demo"/{index.html,manifest.json,listen.wav,mix.wav} "$site/listen/"
# Only use a pre-reviewed, mix-only player. Its links must stay local.
test ! -f "$demo/session.zip" || { echo "Use a player without an editable project" >&2; exit 1; }
if [ -f "$demo/recipe.json" ];then install -m644 "$demo/recipe.json" "$site/listen/";fi
# Recheck the staged bytes, including absence of an editable session.
(cd "$site/listen" && zip -q -0 "$tmp/player.zip" ./*)
"$exe" share-check "$tmp/player.zip" "$(sha256sum "$tmp/player.zip" | cut -d' ' -f1)" >/dev/null
"$exe" snapshot "$portable/Example/takes.json" Lanes:Front "$site/tracks.png"
chmod 644 "$site/tracks.png"
sed -i "s/@VERSION@/$version/g" "$site/index.html"
if [ -f "$app/Licenses/dependencies.json" ]; then
    install -m644 "$app/Licenses/dependencies.json" "$site/"
else
    sed -i '/href="dependencies.json"/d' "$site/index.html"
fi
(
    cd "$site"
    sha256sum "$deb" "$tarball" > SHA256SUMS
    sha256sum --check SHA256SUMS
    cat >release.json <<END
{
  "product": "smidja", "version": "$version", "target": "linux-x86_64",
  "files": {
    "$deb": "$(sha256sum "$deb" | cut -d' ' -f1)",
    "$tarball": "$(sha256sum "$tarball" | cut -d' ' -f1)"
  }
}
END
    "$exe" update-check release.json "$deb"
    "$exe" update-check release.json "$tarball"
)
mkdir -p "$(dirname "$out")"
mv -T "$site" "$out"
