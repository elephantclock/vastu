const failure = document.getElementById("failure");
const diagnostics = document.createElement("div");
diagnostics.id = "build-diagnostics";
diagnostics.setAttribute("role", "alert");
document.body.appendChild(diagnostics);
const socket = new WebSocket("ws://" + location.host + "/ws?sync=1");
socket.binaryType = "arraybuffer";
const pending = [];
let revision = null;
let incoming;
function report(error) { failure.textContent = String(error); }
function patch(update, bytes) {
    if (update <= revision) return;
    try {
        wasm_bindgen.apply_patch(new Uint8Array(bytes));
        revision = update;
    } catch (error) { report(error); }
}
socket.onmessage = event => {
    if (event.data === "reload") location.reload();
    else if (typeof event.data === "string" && event.data.startsWith("diagnostics:"))
        diagnostics.textContent = event.data.slice("diagnostics:".length);
    else if (typeof event.data === "string") incoming = BigInt(event.data);
    else if (revision === null) pending.push([incoming, event.data]);
    else patch(incoming, event.data);
};
socket.onclose = () => report("W-VIEW-LIVE at /ws: connection closed. Reload to reconnect.");
const opened = new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error("E-VIEW-LIVE at /ws: connection failed. Reload to reconnect."));
});
(async () => {
    await opened;
    const [response] = await Promise.all([
        fetch("/scene.vscn"), wasm_bindgen({ module_or_path: "/viewer_bg.wasm" }),
    ]);
    if (!response.ok) throw new Error("E-VIEW-SCENE at /scene.vscn: reload after rebuilding the world.");
    await wasm_bindgen.start(new Uint8Array(await response.arrayBuffer()));
    revision = BigInt(response.headers.get("X-Vastu-Revision"));
    pending.forEach(([id, bytes]) => patch(id, bytes));
    pending.length = 0;
})().catch(report);
