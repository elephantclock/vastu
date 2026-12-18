async function startReplay(scene, timeline) {
    const duration = JSON.parse(new TextDecoder().decode(timeline)).duration;
    if (!Number.isFinite(duration) || duration < 10 || duration > 20) {
        throw new Error("E-REPLAY-001 at timeline: invalid duration. Regenerate the replay.");
    }
    await wasm_bindgen.start_replay(scene, timeline);
    const toggle = document.getElementById("replay-play");
    const scrub = document.getElementById("replay-scrub");
    const time = document.getElementById("replay-time");
    let position = 0;
    let origin;
    let animation;
    function seek(seconds) {
        position = Math.max(0, Math.min(seconds, duration));
        wasm_bindgen.seek_replay(position);
        scrub.value = position;
        time.textContent = position.toFixed(1) + " / " + duration.toFixed(1) + " s";
    }
    function pause() {
        cancelAnimationFrame(animation);
        animation = undefined;
        origin = undefined;
        toggle.textContent = "Play";
    }
    function fail(error) {
        pause();
        document.getElementById("failure").textContent = String(error);
    }
    function tick(now) {
        try {
            origin ??= now - position * 1000;
            seek((now - origin) / 1000);
            if (position >= duration) pause();
            else animation = requestAnimationFrame(tick);
        } catch (error) {
            fail(error);
        }
    }
    toggle.addEventListener("click", () => {
        if (animation !== undefined) {
            pause();
        } else {
            if (position >= duration) position = 0;
            toggle.textContent = "Pause";
            animation = requestAnimationFrame(tick);
        }
    });
    scrub.addEventListener("input", () => {
        try {
            origin = undefined;
            seek(scrub.valueAsNumber);
        } catch (error) {
            fail(error);
        }
    });
    scrub.max = duration;
    seek(0);
    toggle.disabled = false;
    scrub.disabled = false;
}
