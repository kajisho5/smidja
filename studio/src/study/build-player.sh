#!/bin/sh
set -eu
cd "$(dirname "$0")"
sccache "$(rustup which rustc)" --edition 2024 --crate-type cdylib \
    --target wasm32-unknown-unknown -C opt-level=z -C panic=abort -C strip=symbols \
    web_player.rs -o player.wasm
chmod 644 player.wasm
