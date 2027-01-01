#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# why: apps started from the macOS Dock do not inherit the shell's PATH
PATH="$PWD/scripts/visual_stubs:$HOME/.cargo/bin:$PATH"
export PATH
output=target/visual
references=visual/references
# why: six already keep the GPU busy, and more would only wait for it
at_once=6

usage() {
    echo 'usage: scripts/visual.sh check [NAME...] | approve [NAME...] | list' >&2
    exit 2
}

[ $# -gt 0 ] || usage
command=$1
shift

if [ "$command" = approve ]; then
    [ $# -gt 0 ] || set -- $(cd "$output/actual" && ls | sed 's/\.png$//')
    mkdir -p "$references"
    for name in "$@"; do
        cp "$output/actual/$name.png" "$references/$name.png"
        echo "approved $name"
    done
    exit
fi

cargo build --locked --quiet --features visual-check
# why: a build of the app in the meantime would replace the program while it runs
check=target/visual-check
# why: macOS kills a program whose file was overwritten since it last ran
rm -f "$check"
cp target/debug/house-3d "$check"

case $command in
list) exec "$check" ;;
check) ;;
*) usage ;;
esac

last=$("$check" | tail -n 1)
if [ $# -gt 0 ]; then
    names=$(printf '%s\n' "$@")
else
    names=$("$check" | sed '$d')
fi

# why: pictures of an earlier run would look like results of this one
rm -rf "$output"
mkdir -p "$output"
results=$output/results.txt
printf '%s\n' "$names" | xargs -P "$at_once" -n 1 "$check" 2>"$output/log.txt" | tee "$results" || true
[ $# -gt 0 ] || "$check" "$last" 2>>"$output/log.txt" | tee -a "$results" || true
rm -rf "$output/files"

wanted=$(printf '%s\n' "$names" | wc -l)
[ $# -gt 0 ] || wanted=$((wanted + 1))
passed=$(grep -c '^ok ' "$results" || true)
echo "$passed of $((wanted)) checks passed"
# why: a check that crashed prints nothing, so only the count shows that it is missing
[ "$passed" -eq "$wanted" ]
