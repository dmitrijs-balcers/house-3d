#!/bin/sh
# why: blocking again after a failed retry could loop forever
[ "$(jq -r '.stop_hook_active')" = true ] && exit 0
cd "$CLAUDE_PROJECT_DIR" || exit 0
[ -z "$(git status --porcelain -- '*.rs' Cargo.toml Cargo.lock rust-toolchain.toml)" ] && exit 0
scripts/check.sh 1>&2 || exit 2
