# Vastu viewer

The native library provides the scene codec, camera controller, CPU picking and offline HTML packaging. The browser host in `web` uses the same scene types and preview WGSL as the native renderer.

## Build and run

From the repository root with the stable Rust toolchain:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.127 --locked
crates/vastu-viewer/build-web.sh
cargo run -p vastu-viewer --example share_demo -- /tmp/share_demo.html
```

Open `/tmp/share_demo.html` directly in a browser. The build script emits `web/pkg/viewer.js` and `web/pkg/viewer_bg.wasm.gz`. Native builds copy those files into Cargo's build output for embedding. Re-run the browser build after changing its Rust, WGSL or WASM dependencies. When the browser output is missing, the native scene and camera library still builds and operations that need the embedded viewer return `E-VIEW-WEB`.

The browser is a standalone Cargo workspace. Cargo's unfiltered metadata for `wgpu` resolves optional native driver bindings even for a wasm-only dependency. The root workspace gate checks the native packages, and the browser dependency tree can be inspected with `cargo tree --manifest-path crates/vastu-viewer/web/Cargo.toml --target wasm32-unknown-unknown`. The build script keeps browser lock resolution in a temporary directory on Cargo 1.97 and newer.

## Navigation

- Drag to orbit, scroll to zoom and right-drag to pan. Touch uses one finger to orbit and two fingers to pan and pinch.
- Use WASD to walk at the current elevation, F to toggle flight and O to return to orbit. Drag to look and scroll to adjust speed. The mode buttons and touch joystick also support movement.
- Press 1–9 to jump to a named camera or open the camera list. Press M and select two points on the scene to measure their straight-line distance. H opens help, and the backtick/tilde key toggles statistics.

WebGPU and WebGL2 share the renderer's material sampling, metallic-roughness lighting, atmosphere, fog and tone mapping. WebGPU uses the preview renderer's sun shadow pass. WebGL2 omits that pass and caps canvas scaling at one device pixel per CSS pixel. Both backends share mesh buffers across placements and cull each instance against the camera frustum.

## Scene and patch format

VSCN version 1 begins with four ASCII bytes `VSCN`, followed by a little-endian u16 version, a little-endian u32 uncompressed byte length, then a zlib-compressed Postcard payload. The payload serializes the shared `Scene` followed by a sorted map of texture paths to embedded PNG bytes. Geometry and transforms retain construction precision. PNG and JPEG inputs can be resolved beneath the asset root and embedded as PNGs. Decoding limits the expanded payload to 256 MiB.

VSPT uses the same envelope with `VSPT` as the magic and a `Patch` payload. Each edit table maps an id to a replacement or a deletion. Apply the entire patch at once so new references can resolve within the same patch. Cameras, world name and look come from the full snapshot. Camera control state stays local to the viewer. A patch can replace a texture under the same id.

`share_html` returns a single HTML document and a size report ordered largest part first. Tier 1 caps texture edges at 512 pixels, tier 2 at 2048, and tier 3 preserves source resolution up to 8192. The share embeds its own gzip-compressed WASM, sync initialization glue and chunked VSCN data. Its content security policy blocks network connections.

The shared scene has no check-status field. The overlay displays scene name, renderer backend, camera list, frame rate and total triangle count.
