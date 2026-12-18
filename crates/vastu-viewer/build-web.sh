#!/usr/bin/env bash
# Build the browser host and stage deterministic artifacts for native embedding.
set -euo pipefail
viewer_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
if [[ $(wasm-bindgen --version) != 'wasm-bindgen 0.2.127' ]]; then
    echo 'E-VIEW-WEB at wasm-bindgen: install wasm-bindgen-cli 0.2.127 with cargo install --version 0.2.127 --locked wasm-bindgen-cli.' >&2
    exit 1
fi
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
target_dir=${CARGO_TARGET_DIR:-"$viewer_dir/../../target/viewer-web"}
# Cargo 1.97+ can keep the browser workspace's lockfile with its build output.
export CARGO_RESOLVER_LOCKFILE_PATH=${CARGO_RESOLVER_LOCKFILE_PATH:-"$scratch/Cargo.lock"}
cargo build --manifest-path "$viewer_dir/web/Cargo.toml" --target-dir "$target_dir" \
    --release --target wasm32-unknown-unknown
wasm-bindgen --target no-modules --no-typescript --out-name viewer --out-dir "$scratch" \
    "$target_dir/wasm32-unknown-unknown/release/vastu_viewer_web.wasm"
gzip -n -9 -c "$scratch/viewer_bg.wasm" > "$scratch/viewer_bg.wasm.gz"
mkdir -p "$viewer_dir/web/pkg"
cp "$scratch/viewer.js" "$scratch/viewer_bg.wasm.gz" "$viewer_dir/web/pkg/"
wc -c "$viewer_dir/web/pkg/viewer.js" "$viewer_dir/web/pkg/viewer_bg.wasm.gz"
