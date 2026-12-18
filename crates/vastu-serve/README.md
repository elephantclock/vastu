# Local viewer server

Call `vastu_viewer::encode_scene` and pass the result to `serve`. Use `ServeOptions::default()` to let the operating system choose a free port, or set a port explicitly. Open the URL from `ServerHandle::url`. The listener accepts only IPv4 loopback and accepts browser WebSockets from its own origin.

`ServerHandle::push_patch` accepts a VSPT patch from `vastu_viewer::encode_patch`. It validates the patch against the current snapshot and broadcasts the binary patch at `/ws`. New viewers receive the latest snapshot at `/scene.vscn`. The browser negotiates revisions at `/ws?sync=1` to avoid applying a patch already present in its HTTP snapshot. Slow clients with a full update queue are disconnected and can reload to resynchronize.

`Watcher::new` watches a list of explicit paths, including initially missing files. It polls modification times and lengths every 200 ms and calls the rebuild callback once observed changes settle for 50 ms. The callback can rebuild a world, encode changes and push a patch. Paths and filesystem errors arrive on the watcher thread. Shut down the watcher before shutting down the server.

Build browser resources with `crates/vastu-viewer/build-web.sh` when changing the viewer. The native binary embeds them during its next build.
