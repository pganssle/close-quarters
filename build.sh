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
.tools/bin/wasm-bindgen --target web --no-typescript --out-dir target/dist \
    "target/wasm32-unknown-unknown/$profile/client.wasm"
cp web/* target/dist/
if [[ $profile == wasm-release ]]; then
    gzip --best --keep target/dist/client_bg.wasm
fi

rm -rf dist
mv target/dist dist
du -h dist/client_bg.wasm* | sed 's/^/built /'
