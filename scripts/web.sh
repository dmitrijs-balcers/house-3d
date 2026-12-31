#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# why: apps started from the macOS Dock do not inherit the shell's PATH
PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
bundle=target/bevy_web/web-release/house-3d

# why: the Bevy CLI would stop and ask to install a missing tool
for tool in bevy wasm-bindgen wasm-opt; do
    if ! command -v "$tool" >/dev/null; then
        echo "$tool is not installed" >&2
        exit 1
    fi
done

# why: wasm-bindgen adds snippets here and never removes old ones
rm -rf target/wasm32-unknown-unknown/web-release/snippets "$bundle"

# why: Cargo does not notice files added to houses/ or lands/, which this module compiles into the app
touch src/files/bundle.rs

bevy build --locked --release --bin house-3d web --bundle --wasm-opt=-Os --wasm-opt=--strip-debug

# why: the browser cannot tell the full size of a compressed download, which the progress bar needs
bytes=$(wc -c <"$bundle/build/house-3d_bg.wasm" | tr -d ' ')
sed "s/id=\"progress\"/& data-bytes=\"$bytes\"/" web/index.html >"$bundle/index.html"
grep -q "data-bytes=\"$bytes\"" "$bundle/index.html"

find "$bundle" -name .DS_Store -delete
compress() {
    find "$bundle" -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.css' -o -name '*.html' \
        -o -name '*.svg' -o -name '*.md' -o -name '*.txt' -o -name '*.ttf' -o -name '*.gltf' \
        -o -name '*.bin' \) -exec "$@" {} +
}
compress gzip -9 -n -k
if command -v brotli >/dev/null; then
    compress brotli -q 11 -k
fi

du -sh "$bundle"
ls -l "$bundle/build"
