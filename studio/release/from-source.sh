#!/bin/bash
# Produce an unsigned candidate from the repository's own practice score.
set -euo pipefail
umask 022
test "$#" = 1 || { echo 'Usage: VOLUND_ROOT=/path/to/volund release/from-source.sh NEW_SITE' >&2; exit 2; }
out=$(realpath -m "$1")
test ! -e "$out"
VOLUND_ROOT=$(realpath "${VOLUND_ROOT:?Supply the pinned VOLUND checkout}")
export VOLUND_ROOT
cd "$(dirname "$0")/.."
test "$(git -C "$VOLUND_ROOT" rev-parse HEAD)" = "$(cat release/volund-rev)" || { echo 'Wrong VOLUND revision' >&2; exit 1; }
test -z "$(git -C "$VOLUND_ROOT" status --porcelain)" || { echo 'Use an unmodified VOLUND checkout' >&2; exit 1; }
export RUSTC_WRAPPER=sccache
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
assets="$tmp/assets"
player_template="$PWD/release/tempo-player.json.in"
mkdir -p "$assets/FX" "$assets/Example"
cargo build --locked --release --features desktop
exe=$(realpath "${CARGO_TARGET_DIR:-target}/release/smidja")
(cd "$VOLUND_ROOT" && cargo build --locked --release --target-dir target)
tool="$VOLUND_ROOT/target/release/volund"
for model in compressor eq; do
    (cd "plugins/$model" && "$tool" check && "$tool" forge)
done
install -m755 "plugins/compressor/build/SMIDJA Compressor.clap" "plugins/eq/build/SMIDJA EQ.clap" "$assets/FX/"
cargo metadata --format-version 1 --locked --features desktop --filter-platform x86_64-unknown-linux-gnu > "$tmp/meta.json"
cargo run --locked --release --features desktop --example distribution -- "$tmp/meta.json" "$VOLUND_ROOT" "$assets/Licenses"
install -m644 examples/{tempo.musicxml,tempo.proof.json,recipe.json,scan.png,scan.pdf} "$assets/Example/"
(
    cd "$assets/Example"
    "$exe" session-disk tempo.json tempo.musicxml
    "$exe" mix-proof tempo.json "$tmp/compare.json" tempo.proof.json
    "$exe" midi-export tempo.json tempo.mid
    "$exe" mix-chain tempo.json eq.json Keys add "../FX/SMIDJA EQ.clap" mid 3
    "$exe" mix-chain eq.json disk-fx.json Keys add "../FX/SMIDJA Compressor.clap" threshold -18
    "$exe" mix-proof disk-fx.json proof.json - ../FX/*.clap
    "$exe" mix tempo.json "$tmp/Front.wav"
    "$exe" mix disk-fx.json "$tmp/Room.wav" ../FX/*.clap
    "$exe" midi-edit tempo.json pad.json Keys voice pad
    "$exe" mix pad.json "$tmp/Close.wav"
    "$exe" session-disk disk.json "$tmp/Front.wav" "$tmp/Room.wav" "$tmp/Close.wav"
    "$exe" mix-lanes disk.json lanes.json Front add Room Close
    "$exe" mix-lanes lanes.json takes.json Front comp 2 24000 48000
    "$exe" mix-items disk.json items.json reverse Front:1
    "$exe" mix-cue tempo.json sections.json region 0 96000 A
    "$exe" midi-edit tempo.json expression.json Keys pedal 0 0 127
    "$exe" practice tempo.json Keys 2 2 "$tmp/lesson" "2小節目の和音を同時に弾き始める"
    install -m644 "$tmp/lesson"/{practice.json,practice.mid,lesson.json} .
    "$exe" score-scan scan.png 1 ../ScoreReview
    # Pin the rendered fixture. Plugin binaries (and thus the session hash)
    # may differ with the compiler. No user session is accepted by this build.
    grep -Fq '"pcm_sha256": "78c6732d87bd8c09f4a0be29e14e0c2b1fb2670d3c883c46901863daa063ce17"' proof.json
    session=$(sed -n 's/.*"project_sha256": "\([a-f0-9]*\)".*/\1/p' proof.json)
    [[ "$session" =~ ^[0-9a-f]{64}$ ]]
    sed "s/@SESSION@/$session/" "$player_template" > "$tmp/tempo-player.json"
    "$exe" share-web disk-fx.json "$tmp/tempo-player.json" "$tmp/demo.zip" ../FX/*.clap
    "$exe" share-check "$tmp/demo.zip" "$(sha256sum "$tmp/demo.zip" | cut -d' ' -f1)" > "$tmp/check.json"
    unzip -q "$tmp/demo.zip" -d "$tmp/player"
)
for pair in 'Demo tempo' 'AudioDemo disk' 'PracticeDemo practice' 'ScoreDemo tempo' 'DiskFXDemo disk-fx' 'DiskDemo disk' 'LanesDemo takes' 'ItemsDemo items' 'RegionDemo sections' 'ExpressionDemo expression'; do
    cat > "$assets/${pair% *}" <<END
#!/bin/sh
set -eu
here=\$(CDPATH= cd -- "\$(dirname -- "\$0")" && pwd)
exec "\$here/Start" "\$here/Example/${pair#* }.json"
END
done
release/build.sh "$assets" "$tmp/player" "$out"
