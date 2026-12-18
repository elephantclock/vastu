#![cfg(target_arch = "wasm32")]

mod gpu;
mod materials;
mod shader;
mod shadow_cache;

use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, BTreeSet},
};

use glam::{DVec2, DVec3, DVec4};
use vastu_render::reveal::{Presentation, RevealGeometry};
use vastu_replay::Timeline;
use vastu_viewer::{Controller, Mode, Motion, ViewerScene, decode_scene, pick, projection};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{
    AddEventListenerOptions, Document, Element, Event, EventTarget, HtmlCanvasElement,
    KeyboardEvent, PointerEvent, WheelEvent, Window,
};

use gpu::Gpu;

thread_local! {
    static APP: OnceCell<RefCell<App>> = const { OnceCell::new() };
    static FRAME: OnceCell<Closure<dyn FnMut(f64)>> = const { OnceCell::new() };
}

const HELP: &str = "Drag to orbit. Right-drag to pan. Scroll or pinch to zoom. Two fingers pan. WASD walks, F toggles flight, O returns to orbit. Drag to look in walk or fly mode. Scroll sets movement speed. Keys 1–9 jump to cameras. M measures. H shows help. ~ toggles stats.";

fn dom_error(message: &str) -> JsError {
    JsError::new(&format!(
        "E-VIEW-DOM at viewer page: {message}. Open the generated viewer HTML in a modern browser."
    ))
}

fn window() -> Result<Window, JsError> {
    web_sys::window().ok_or_else(|| dom_error("window unavailable"))
}

fn document() -> Result<Document, JsError> {
    window()?
        .document()
        .ok_or_else(|| dom_error("document unavailable"))
}

fn element(id: &str) -> Result<Element, JsError> {
    document()?
        .get_element_by_id(id)
        .ok_or_else(|| dom_error(&format!("missing element {id}")))
}

pub(crate) fn report(message: &str) {
    web_sys::console::error_1(&JsValue::from_str(message));
    if let Ok(element) = element("failure") {
        element.set_text_content(Some(message));
    }
}

fn report_dom(value: JsValue) {
    report(&format!(
        "E-VIEW-DOM at browser events: {value:?}. Reload the viewer."
    ));
}

/// Initialize an interactive viewer in the page's canvas from a full VSCN snapshot.
#[wasm_bindgen]
pub async fn start(bytes: &[u8]) -> Result<(), JsValue> {
    start_view(bytes, None).await
}

/// Initialize the offline replay with its serialized timeline.
#[wasm_bindgen]
pub async fn start_replay(bytes: &[u8], timeline: &[u8]) -> Result<(), JsValue> {
    let timeline = serde_json::from_slice(timeline)
        .map_err(|e| dom_error(&format!("invalid replay timeline: {e}")))?;
    start_view(bytes, Some(timeline)).await
}

async fn start_view(bytes: &[u8], timeline: Option<Timeline>) -> Result<(), JsValue> {
    let world = decode_scene(bytes).map_err(|e| JsError::new(&e.to_string()))?;
    let mut canvas = element("viewport")?.dyn_into::<HtmlCanvasElement>()?;
    let mut gpu = if wgpu::util::is_browser_webgpu_supported().await {
        match Gpu::new(canvas.clone(), true).await {
            Ok(gpu) => gpu,
            Err(error) => {
                fallback_warning(&error);
                canvas = replace_canvas(&canvas)?;
                Gpu::new(canvas.clone(), false)
                    .await
                    .map_err(|e| JsError::new(&e))?
            }
        }
    } else {
        Gpu::new(canvas.clone(), false)
            .await
            .map_err(|e| JsError::new(&e))?
    };
    gpu.sync(&world, None).map_err(|e| JsError::new(&e))?;
    let controller = Controller::new(&world.scene).map_err(|e| JsError::new(&e.to_string()))?;
    let hud = Hud::new(&world, gpu.backend())?;
    let interactive = timeline.is_none();
    let replay = timeline.map(|timeline| Replay {
        geometry: RevealGeometry::new(&world.scene),
        timeline,
        presentation: None,
        time: 0.,
        aspect: 0.,
    });
    APP.with(|app| {
        app.set(RefCell::new(App {
            controller,
            replay,
            world,
            gpu,
            canvas: canvas.clone(),
            hud,
            keys: BTreeSet::new(),
            pointers: BTreeMap::new(),
            joystick: None,
            measure: Measure::Off,
            last_time: None,
            stats_time: 0.,
            fps_frames: 0,
            fps_elapsed: 0.,
            failed: false,
        }))
        .map_err(|_| dom_error("viewer already started"))
    })?;
    if interactive {
        attach_canvas_events(&canvas)?;
        attach_controls()?;
    } else {
        seek_replay(0.)?;
    }
    FRAME.with(|frame| {
        frame
            .set(Closure::new(on_frame))
            .map_err(|_| dom_error("animation already started"))
    })?;
    schedule()?;
    Ok(())
}

/// Show the replay at a time in seconds.
#[wasm_bindgen]
pub fn seek_replay(seconds: f64) -> Result<(), JsError> {
    with_app(|app| {
        let aspect = viewport_aspect(&app.canvas);
        let replay = app
            .replay
            .as_mut()
            .ok_or_else(|| dom_error("replay is not initialized"))?;
        let presentation = replay
            .timeline
            .sample_at_aspect(seconds, &app.world.scene.look, aspect)
            .map_err(|error| JsError::new(&error.to_string()))?;
        if !app.failed {
            let groups = replay
                .geometry
                .placements(&app.world.scene, &presentation)
                .map_err(|error| JsError::new(&error.to_string()))?;
            app.gpu.replay_placements(&groups);
        }
        replay.time = seconds;
        replay.aspect = aspect;
        replay.presentation = Some(presentation);
        Ok(())
    })
    .ok_or_else(|| dom_error("viewer is not initialized"))?
}

/// Apply a VSPT scene patch while retaining the interactive camera.
#[wasm_bindgen]
pub fn apply_patch(bytes: &[u8]) -> Result<(), JsError> {
    with_app(|app| {
        let patch = app
            .world
            .apply_patch(bytes)
            .map_err(|e| JsError::new(&e.to_string()))?;
        if !app.failed
            && let Err(error) = app.gpu.sync(&app.world, Some(&patch))
        {
            app.failed = true;
            return Err(JsError::new(&error));
        }
        app.hud.triangles = app.world.scene.triangle_count();
        app.hud.update_stats();
        if !matches!(app.measure, Measure::Off) {
            app.set_measure(Measure::First);
        }
        Ok(())
    })
    .ok_or_else(|| dom_error("viewer is not initialized"))?
}

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.get().map(|app| f(&mut app.borrow_mut())))
}

fn schedule() -> Result<(), JsValue> {
    let window = window()?;
    FRAME.with(|frame| {
        let callback = frame
            .get()
            .ok_or_else(|| dom_error("missing animation callback"))?;
        window.request_animation_frame(callback.as_ref().unchecked_ref())?;
        Ok(())
    })
}

fn on_frame(ms: f64) {
    let keep_running = with_app(|app| app.tick(ms)).unwrap_or(false);
    if keep_running && let Err(error) = schedule() {
        report_dom(error);
    }
}

fn replace_canvas(previous: &HtmlCanvasElement) -> Result<HtmlCanvasElement, JsValue> {
    let canvas = previous.clone_node()?.dyn_into::<HtmlCanvasElement>()?;
    previous.replace_with_with_node_1(&canvas)?;
    Ok(canvas)
}

fn fallback_warning(error: &str) {
    web_sys::console::warn_1(&JsValue::from_str(&format!(
        "W-VIEW-WEBGL at browser renderer: {error} Retrying with WebGL2."
    )));
}

async fn recover_webgl(previous: HtmlCanvasElement) -> Result<(), JsValue> {
    let canvas = replace_canvas(&previous)?;
    let mut gpu = Gpu::new(canvas.clone(), false)
        .await
        .map_err(|e| JsError::new(&e))?;
    with_app(|app| {
        gpu.sync(&app.world, None).map_err(|e| JsError::new(&e))?;
        if let Some(replay) = &app.replay {
            if let Some(presentation) = &replay.presentation {
                let groups = replay
                    .geometry
                    .placements(&app.world.scene, presentation)
                    .map_err(|error| JsError::new(&error.to_string()))?;
                gpu.replay_placements(&groups);
            }
        } else {
            attach_canvas_events(&canvas)?;
        }
        app.hud.backend = gpu.backend();
        app.hud.update_stats();
        app.gpu = gpu;
        app.canvas = canvas;
        app.pointers.clear();
        app.last_time = None;
        app.failed = false;
        Ok::<_, JsValue>(())
    })
    .ok_or_else(|| dom_error("viewer is not initialized"))??;
    schedule()
}

#[derive(Clone, Copy)]
struct Pointer {
    position: DVec2,
    start: DVec2,
    pan: bool,
    dragged: bool,
}

enum Measure {
    Off,
    First,
    Second(DVec3),
}

struct Replay {
    geometry: RevealGeometry,
    timeline: Timeline,
    presentation: Option<Presentation>,
    time: f64,
    aspect: f64,
}

struct App {
    controller: Controller,
    replay: Option<Replay>,
    world: ViewerScene,
    gpu: Gpu,
    canvas: HtmlCanvasElement,
    hud: Hud,
    keys: BTreeSet<String>,
    pointers: BTreeMap<i32, Pointer>,
    joystick: Option<(i32, DVec2, DVec2)>,
    measure: Measure,
    last_time: Option<f64>,
    stats_time: f64,
    fps_frames: u32,
    fps_elapsed: f64,
    failed: bool,
}

impl App {
    fn tick(&mut self, ms: f64) -> bool {
        if self.failed {
            return false;
        }
        let elapsed = self
            .last_time
            .replace(ms)
            .map_or(0., |last| (ms - last) / 1000.);
        let axis = |positive, negative| {
            f64::from(self.keys.contains(positive)) - f64::from(self.keys.contains(negative))
        };
        let joystick = self.joystick.map_or(DVec2::ZERO, |(_, _, motion)| motion);
        let previous_mode = self.controller.mode();
        self.controller.update(
            elapsed.min(0.1),
            Motion {
                forward: axis("w", "s") - joystick.y,
                right: axis("d", "a") + joystick.x,
            },
        );
        if previous_mode != self.controller.mode() {
            self.hud.show_mode(self.controller.mode());
        }
        let draw = match &mut self.replay {
            Some(replay) => {
                let aspect = viewport_aspect(&self.canvas);
                if replay.aspect != aspect {
                    match replay.timeline.sample_at_aspect(
                        replay.time,
                        &self.world.scene.look,
                        aspect,
                    ) {
                        Ok(frame) => {
                            replay.presentation = Some(frame);
                            replay.aspect = aspect;
                        }
                        Err(error) => {
                            self.failed = true;
                            report(&error.to_string());
                            return false;
                        }
                    }
                }
                self.gpu.draw_replay(
                    replay
                        .presentation
                        .as_ref()
                        .expect("replay samples before scheduling"),
                )
            }
            None => self.gpu.draw(&self.world, self.controller.camera()),
        };
        if let Err(error) = draw {
            self.failed = true;
            if self.gpu.is_webgpu() {
                fallback_warning(&error);
                let canvas = self.canvas.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(error) = recover_webgl(canvas).await {
                        report_dom(error);
                    }
                });
            } else {
                report(&error);
            }
            return false;
        }
        self.fps_frames += 1;
        self.fps_elapsed += elapsed;
        if ms - self.stats_time >= 500. && self.fps_elapsed > 0. {
            self.hud.fps = f64::from(self.fps_frames) / self.fps_elapsed;
            self.hud.update_stats();
            self.stats_time = ms;
            self.fps_frames = 0;
            self.fps_elapsed = 0.;
        }
        true
    }

    fn switch_mode(&mut self, mode: Mode) {
        self.controller.set_mode(mode);
        self.hud.show_mode(mode);
    }

    fn jump(&mut self, index: usize) {
        if let Some(camera) = self.world.scene.cameras.get(index)
            && let Err(error) = self.controller.jump_to(camera)
        {
            report(&error.to_string());
        }
    }

    fn set_measure(&mut self, measure: Measure) {
        self.hud.status.set_text_content(match measure {
            Measure::Off => None,
            Measure::First => Some("Measure · select the first point"),
            Measure::Second(_) => Some("Measure · select the second point"),
        });
        self.measure = measure;
    }

    fn toggle_measure(&mut self) {
        let measure = if matches!(self.measure, Measure::Off) {
            Measure::First
        } else {
            Measure::Off
        };
        self.set_measure(measure);
    }

    fn measure_click(&mut self, position: DVec2) {
        if matches!(self.measure, Measure::Off) {
            return;
        }
        let width = f64::from(self.canvas.client_width().max(1));
        let height = f64::from(self.canvas.client_height().max(1));
        let camera = self.controller.camera();
        let result = projection(camera, width / height).and_then(|matrix| {
            let clip = DVec4::new(
                position.x / width * 2. - 1.,
                1. - position.y / height * 2.,
                0.,
                1.,
            );
            let ray = matrix.inverse() * clip;
            pick(&self.world.scene, camera.position, ray.truncate().into())
        });
        match result {
            Ok(Some(hit)) => {
                let point = DVec3::from(hit.point);
                match self.measure {
                    Measure::First => self.set_measure(Measure::Second(point)),
                    Measure::Second(first) => {
                        self.measure = Measure::First;
                        let distance = first.distance(point);
                        self.hud.status.set_text_content(Some(&format!(
                            "{distance:.3} m · select a new first point"
                        )));
                    }
                    Measure::Off => {}
                }
            }
            Ok(None) => self
                .hud
                .status
                .set_text_content(Some("No surface here. Select a point on the world.")),
            Err(error) => report(&error.to_string()),
        }
    }

    fn pointer_down(&mut self, event: &PointerEvent) {
        let position = point(event);
        let pan = event.button() == 2 || event.shift_key();
        let id = event.pointer_id();
        self.pointers.insert(
            id,
            Pointer {
                position,
                start: position,
                pan,
                dragged: false,
            },
        );
        if self.pointers.len() > 1 {
            for pointer in self.pointers.values_mut() {
                pointer.dragged = true;
            }
        }
        if let Err(error) = self.canvas.set_pointer_capture(id) {
            report_dom(error);
        }
    }

    fn pointer_move(&mut self, event: &PointerEvent) {
        let id = event.pointer_id();
        let companion = self
            .pointers
            .iter()
            .find(|(key, _)| **key != id)
            .map(|(_, p)| p.position);
        let Some(pointer) = self.pointers.get_mut(&id) else {
            return;
        };
        let position = point(event);
        let previous = pointer.position;
        let delta = position - previous;
        pointer.position = position;
        if position.distance_squared(pointer.start) > 16. {
            pointer.dragged = true;
        }
        let height = f64::from(self.canvas.client_height());
        if let Some(other) = companion {
            self.controller.pan(delta.x * 0.5, delta.y * 0.5, height);
            let old = previous.distance(other);
            let new = position.distance(other);
            if old > 1. && new > 1. && self.controller.mode() == Mode::Orbit {
                self.controller.scroll((old / new).ln());
            }
        } else if pointer.pan {
            self.controller.pan(delta.x, delta.y, height);
        } else if pointer.dragged || matches!(self.measure, Measure::Off) {
            self.controller.rotate(delta.x, delta.y);
        }
    }

    fn pointer_up(&mut self, event: &PointerEvent, released: bool) {
        if let Some(pointer) = self.pointers.remove(&event.pointer_id())
            && released
            && !pointer.pan
            && !pointer.dragged
            && point(event).distance_squared(pointer.start) <= 16.
        {
            self.measure_click(point(event));
        }
    }

    fn key_down(&mut self, event: KeyboardEvent) {
        if event.ctrl_key() || event.meta_key() || event.alt_key() {
            return;
        }
        let key = event.key().to_ascii_lowercase();
        match key.as_str() {
            "w" | "a" | "s" | "d" => {
                self.keys.insert(key);
            }
            _ if event.repeat() => return,
            "f" => {
                self.controller.toggle_fly();
                self.hud.show_mode(self.controller.mode());
            }
            "o" => self.switch_mode(Mode::Orbit),
            "m" => self.toggle_measure(),
            "h" => self.hud.toggle_help(),
            "~" | "`" => self.hud.toggle_stats(),
            _ if key.len() == 1 && (b'1'..=b'9').contains(&key.as_bytes()[0]) => {
                self.jump(usize::from(key.as_bytes()[0] - b'1'));
            }
            _ => return,
        }
        event.prevent_default();
    }
}

fn viewport_aspect(canvas: &HtmlCanvasElement) -> f64 {
    f64::from(canvas.client_width().max(1)) / f64::from(canvas.client_height().max(1))
}

fn point(event: &PointerEvent) -> DVec2 {
    DVec2::new(f64::from(event.client_x()), f64::from(event.client_y()))
}

struct Hud {
    status: Element,
    stats: Element,
    help: Element,
    mode: Element,
    backend: &'static str,
    fps: f64,
    triangles: usize,
}

impl Hud {
    fn new(world: &ViewerScene, backend: &'static str) -> Result<Self, JsValue> {
        let root = element("hud")?;
        let title = child(&root, "h1", &world.scene.name)?;
        title.set_attribute("id", "world-name")?;
        let stats = child(&root, "p", "")?;
        stats.set_attribute("id", "stats")?;
        let mode = child(&root, "p", "Orbit")?;
        let modes = child(&root, "div", "")?;
        for (name, mode) in [
            ("Orbit", Mode::Orbit),
            ("Walk", Mode::Walk),
            ("Fly", Mode::Fly),
        ] {
            button(&modes, name, move |app| app.switch_mode(mode))?;
        }
        button(&modes, "Measure", App::toggle_measure)?;
        button(&modes, "Help", |app| app.hud.toggle_help())?;
        let cameras = child(&root, "details", "")?;
        child(&cameras, "summary", "Cameras")?;
        if world.scene.cameras.is_empty() {
            child(&cameras, "p", "No named cameras")?;
        }
        for (index, camera) in world.scene.cameras.iter().enumerate() {
            let label = if index < 9 {
                format!("{} · {}", index + 1, camera.id)
            } else {
                camera.id.clone()
            };
            button(&cameras, &label, move |app| app.jump(index))?;
        }
        let help = child(&root, "p", HELP)?;
        help.set_attribute("hidden", "")?;
        let status = child(&root, "p", "")?;
        status.set_attribute("role", "status")?;
        let hud = Self {
            status,
            stats,
            help,
            mode,
            backend,
            fps: 0.,
            triangles: world.scene.triangle_count(),
        };
        hud.update_stats();
        Ok(hud)
    }

    fn update_stats(&self) {
        self.stats.set_text_content(Some(&format!(
            "{} · {:.0} FPS · {} triangles",
            self.backend, self.fps, self.triangles
        )));
    }

    fn show_mode(&self, mode: Mode) {
        self.mode.set_text_content(Some(match mode {
            Mode::Orbit => "Orbit",
            Mode::Walk => "Walk",
            Mode::Fly => "Fly",
        }));
        let result = element("joystick").and_then(|el| {
            el.set_attribute("class", if mode == Mode::Orbit { "" } else { "active" })
                .map_err(|_| dom_error("could not set joystick visibility"))
        });
        if let Err(error) = result {
            report_dom(error.into());
        }
    }

    fn toggle_help(&self) {
        toggle_hidden(&self.help);
    }

    fn toggle_stats(&self) {
        toggle_hidden(&self.stats);
    }
}

fn toggle_hidden(element: &Element) {
    let result = if element.has_attribute("hidden") {
        element.remove_attribute("hidden")
    } else {
        element.set_attribute("hidden", "")
    };
    if let Err(error) = result {
        report_dom(error);
    }
}

fn child(root: &Element, name: &str, text: &str) -> Result<Element, JsValue> {
    let el = document()?.create_element(name)?;
    el.set_text_content(Some(text));
    root.append_child(&el)?;
    Ok(el)
}

fn button(root: &Element, text: &str, action: impl Fn(&mut App) + 'static) -> Result<(), JsValue> {
    let button = child(root, "button", text)?;
    button.set_attribute("type", "button")?;
    listen(&button, "click", move |_: Event| {
        with_app(|app| action(app));
    })
}

fn attach_canvas_events(canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
    listen(canvas, "contextmenu", |event: Event| {
        event.prevent_default()
    })?;
    listen(canvas, "pointerdown", |event: PointerEvent| {
        with_app(|app| app.pointer_down(&event));
    })?;
    listen(canvas, "pointermove", |event: PointerEvent| {
        with_app(|app| app.pointer_move(&event));
    })?;
    for name in ["pointerup", "pointercancel", "lostpointercapture"] {
        listen(canvas, name, move |event: PointerEvent| {
            with_app(|app| app.pointer_up(&event, name == "pointerup"));
        })?;
    }
    listen(canvas, "wheel", |event: WheelEvent| {
        let units = match event.delta_mode() {
            WheelEvent::DOM_DELTA_LINE => 0.025,
            WheelEvent::DOM_DELTA_PAGE => 0.25,
            _ => 0.0015,
        };
        with_app(|app| {
            app.controller
                .scroll((event.delta_y() * units).clamp(-1., 1.))
        });
        event.prevent_default();
    })
}

fn attach_controls() -> Result<(), JsValue> {
    let window = window()?;
    listen(&window, "keydown", |event: KeyboardEvent| {
        with_app(|app| app.key_down(event));
    })?;
    listen(&window, "keyup", |event: KeyboardEvent| {
        with_app(|app| app.keys.remove(&event.key().to_ascii_lowercase()));
    })?;
    listen(&window, "blur", |_: Event| {
        with_app(|app| {
            app.keys.clear();
            app.pointers.clear();
            app.joystick = None;
        });
    })?;
    let joystick = element("joystick")?;
    let capture = joystick.clone();
    listen(&joystick, "pointerdown", move |event: PointerEvent| {
        event.prevent_default();
        if let Err(error) = capture.set_pointer_capture(event.pointer_id()) {
            report_dom(error);
        }
        with_app(|app| app.joystick = Some((event.pointer_id(), point(&event), DVec2::ZERO)));
    })?;
    listen(&joystick, "pointermove", |event: PointerEvent| {
        with_app(|app| {
            if let Some((id, origin, motion)) = &mut app.joystick
                && *id == event.pointer_id()
            {
                *motion = ((point(&event) - *origin) / 40.).clamp_length_max(1.);
            }
        });
    })?;
    for name in ["pointerup", "pointercancel", "lostpointercapture"] {
        listen(&joystick, name, |event: PointerEvent| {
            with_app(|app| {
                if app
                    .joystick
                    .is_some_and(|(id, _, _)| id == event.pointer_id())
                {
                    app.joystick = None;
                }
            });
        })?;
    }
    Ok(())
}

fn listen<T: JsCast + 'static>(
    target: &EventTarget,
    event: &str,
    mut action: impl FnMut(T) + 'static,
) -> Result<(), JsValue> {
    let callback: Closure<dyn FnMut(Event)> =
        Closure::own_aborting(move |event: Event| match event.dyn_into::<T>() {
            Ok(event) => action(event),
            Err(error) => report_dom(error.into()),
        });
    let options = AddEventListenerOptions::new();
    options.set_passive(false);
    target.add_event_listener_with_callback_and_add_event_listener_options(
        event,
        callback.as_ref().unchecked_ref(),
        &options,
    )?;
    callback.forget();
    Ok(())
}
