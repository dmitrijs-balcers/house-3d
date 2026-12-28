#!/bin/sh
case "$(jq -r '.tool_input.file_path // empty')" in
*.rs) ;;
*) exit 0 ;;
esac
cd "$CLAUDE_PROJECT_DIR" || exit 0
PATH="$HOME/.cargo/bin:$PATH" cargo fmt 1>&2 || exit 2
