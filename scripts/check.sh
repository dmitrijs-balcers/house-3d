#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# why: apps started from the macOS Dock do not inherit the shell's PATH
PATH="$HOME/.cargo/bin:$PATH"

cargo fmt --check

comments=$(grep -rnE --include='*.rs' '(^|[[:space:]])//|/\*' src || true)
forbidden=$(printf '%s' "$comments" | grep -v '// why: ' || true)
if [ -n "$forbidden" ]; then
    printf '%s\n' "$forbidden" >&2
    echo 'Only "// why:" comments are allowed. Make the code explain itself instead.' >&2
    exit 1
fi

cargo clippy --locked --all-targets --quiet -- -D warnings
cargo clippy --locked --all-targets --features visual-check --quiet -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown --bin house-3d --quiet -- -D warnings
cargo test --locked --quiet --features visual-check
