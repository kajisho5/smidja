#!/bin/bash
# Cargo is invoked from studio/. Keep workstation paths out of shipped panic
# messages. Apply these flags only to the app, never to the pinned FX binaries.
set -euo pipefail
export RUSTC_WRAPPER=sccache
flags=${CARGO_ENCODED_RUSTFLAGS:-}
if [[ ! -v CARGO_ENCODED_RUSTFLAGS && -n "${RUSTFLAGS:-}" ]]; then
    read -r -a extra <<< "$RUSTFLAGS"
    printf -v flags '%s\037' "${extra[@]}"
    flags=${flags%$'\037'}
fi
flags+=${flags:+$'\037'}"--remap-path-prefix=$(realpath ..)=/src/smidja"
flags+=$'\037'"--remap-path-prefix=$(realpath "${CARGO_HOME:-$HOME/.cargo}")=/cargo"
export CARGO_ENCODED_RUSTFLAGS="$flags"
exec cargo build --locked --release --features desktop
