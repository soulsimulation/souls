#!/usr/bin/env bash
# Builds the chess-move check (Engine v2 F8, #2823) on v2's pinned toolchain, with a 16 KiB stack so its memory fits
# the hatch's limit, to content/kinds/games/chess_move.wasm: shipped beside the chess table's entry, whose moves name it
# by the hash of those bytes (#7333). `worldd seed --entries` ships it into a world's hatches.
set -euo pipefail
cd "$(dirname "$0")"
RUSTFLAGS="-C link-arg=-zstack-size=16384" cargo build --release --target wasm32-unknown-unknown \
  --target-dir ../../../../../target/chess-move --quiet
out=../../../../../../content/kinds/games/chess_move.wasm
cp ../../../../../target/chess-move/wasm32-unknown-unknown/release/chess_move.wasm "$out"
wc -c "$out"
shasum -a 256 "$out"
