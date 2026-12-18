function binary(id) {
    const chunks = [...document.querySelectorAll("." + id)]
        .map(element => Uint8Array.from(atob(element.textContent), char => char.charCodeAt(0)));
    return new Blob(chunks);
}
(async () => {
    const stream = binary("wasm").stream().pipeThrough(new DecompressionStream("gzip"));
    const module = await new Response(stream).arrayBuffer();
    wasm_bindgen.initSync({ module });
    const scene = new Uint8Array(await binary("scene").arrayBuffer());
    await wasm_bindgen.start(scene);
})().catch(error => {
    document.getElementById("failure").textContent = String(error);
});
