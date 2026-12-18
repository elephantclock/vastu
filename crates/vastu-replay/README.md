# Build replays

Replay compiles the selected world and uses the logical events from that build. The default is a 15-second, 90-degree orbit fitted to the structures and scatter. It ends facing the direction of the first authored camera when the world has one. Set a duration from 10 to 20 seconds with `--seconds` or supply a named world camera with `--camera` for a gentle push-in.

```sh
cargo run -p vastu-cli -- replay --world examples/taj/world.toml --out replay.html
cargo run --release -p vastu-cli -- replay --world examples/taj/world.toml --frames replay-frames --fps 30 --size 1280x720
```

Output paths are relative to the world file. Open `examples/taj/replay.html` in a browser with WebGPU or WebGL2. It includes the scene, textures, viewer and playback controls for offline use. The frame command needs a native headless GPU adapter and a new or empty output directory. PNGs are numbered from `000000.png`. The PNG report includes `output.final_camera` with the pose and field of view for a matching preview.

To encode the frames, run FFmpeg separately with the same frame rate used to render the sequence.

```sh
ffmpeg -framerate 30 -i examples/taj/replay-frames/%06d.png -c:v libx264 -pix_fmt yuv420p examples/taj/replay.mp4
```
