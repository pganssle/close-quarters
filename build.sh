#!/usr/bin/env bash
# Builds the browser client into dist/. Pass --dev for quick, larger builds.
set -euo pipefail
cd "$(dirname "$0")"

profile=wasm-release
[[ ${1:-} == --dev ]] && profile=wasm-dev

# The wasm-bindgen tool must match the library version exactly, so keep a copy
# with the project instead of relying on one installed elsewhere.
want=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')
if [[ $(.tools/bin/wasm-bindgen --version 2>/dev/null) != "wasm-bindgen $want" ]]; then
    cargo install wasm-bindgen-cli --version "$want" --locked --root .tools
fi

cargo build -p client --target wasm32-unknown-unknown --profile "$profile"

rm -rf target/dist
mkdir -p target/dist
cp LICENSE target/dist/
.tools/bin/wasm-bindgen --target no-modules --no-typescript --out-dir target/dist \
    "target/wasm32-unknown-unknown/$profile/client.wasm"
cp web/index.html web/icon.svg web/laurel.svg target/dist/
# Fonts are files too, as far as a page opened from disk is concerned.
{
    for weight in 500 700; do
        printf '@font-face { font-family: "Barlow Condensed"; font-weight: %s; src: url(data:font/woff2;base64,%s); }\n' \
            "$weight" "$(base64 --wrap=0 "assets/fonts/barlow-condensed-$weight.woff2")"
    done
    cat web/style.css
} > target/dist/style.css

# Browsers refuse to load modules or fetch files for a page opened from disk.
# They do run plain scripts, so everything is turned into those: our modules
# are joined into one, and the WebAssembly becomes compressed text.
{
    echo '"use strict"; (() => {'
    sed -E '/^import .* from "\.\/.*";$/d; s/^export //' web/link.js web/avatar.js web/feed.js web/peers.js web/touch.js web/shell.js
    echo '})();'
} > target/dist/page.js
{
    echo 'window.speech = {'
    for line in assets/speech/*.mp3; do
        printf '"%s": "%s",\n' "$(basename "$line" .mp3)" "$(base64 --wrap=0 "$line")"
    done
    echo '};'
} > target/dist/speech.js
{
    echo 'window.sounds = {'
    for first in assets/sounds/*.1.mp3; do
        name=$(basename "$first" .1.mp3)
        printf '"%s": [' "$name"
        for take in "assets/sounds/$name".*.mp3; do
            printf '"%s",' "$(base64 --wrap=0 "$take")"
        done
        echo '],'
    done
    echo '};'
} > target/dist/sounds.js
level=9
[[ $profile == wasm-dev ]] && level=1
{
    printf 'window.clientWasm = "'
    gzip -"$level" --stdout target/dist/client_bg.wasm | base64 --wrap=0
    echo '";'
} > target/dist/client.wasm.js
rm target/dist/client_bg.wasm

rm -rf dist
mv target/dist dist
du -h dist/client.wasm.js | sed 's/^/built /'
