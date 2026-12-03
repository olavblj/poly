#!/bin/sh
# Run by `poly build PROJECT/poly.json linux OUT` from OUT. Builds the shared Rust host and the
# GTK app (incremental: cargo keeps its target folders in OUT/support between builds) and puts
# both executables in OUT/linux.
set -e
MODE="${POLY_BUILD_MODE:-debug}"
FLAG=""
[ "$MODE" = release ] && FLAG="--release"
cargo build --release --manifest-path support/host/Cargo.toml
cargo build $FLAG --manifest-path support/linux/Cargo.toml
cp support/host/target/release/notes-host linux/notes-host
cp "support/linux/target/$MODE/notes" linux/notes
