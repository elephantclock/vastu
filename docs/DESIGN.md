# Vastu: design document (Minimum Lovable Product)

| | |
|---|---|
| Status | Draft v0.1, for review |
| Date | 2026-12-17 |
| Owner | Human product owner (approves scope, scene format, reference frames) |
| Builders | Headless swarm of coding agents (see §16) |
| Related | [ROADMAP](ROADMAP.md), [AGENTS.md](../AGENTS.md), [Mestri guide](../agents/mestri/MESTRI.md) |

---

## 1. Summary

`vastu` is a **pure-Rust, local, agent-native world compiler**. An AI agent (or a person) writes a plain-text world description. `vastu` turns it into a **verified, beautiful, walkable 3D world**: buildings with exact dimensions, terrain, rivers, vegetation, materials and lighting. It **proves** the result is correct (dimensions, budgets, reference images) and **shares** it as a single file anyone can open in a browser. It exports to Unreal, Godot and any glTF tool.

**One-line promise:** *describe a place, and seconds later walk through it, with exact measurements.*

## 2. Goals and non-goals

### Goals (MLP)
1. **Seconds to first wow:** `vastu new <template>` gives a walkable world in a browser in under 10 s.
2. **Exact geometry:** structures match their specification to ±1 cm; booleans never fail silently.
3. **Agent-native:** text in; JSON out on every command; errors carry codes and fix hints; deterministic, cached builds.
4. **Beautiful by default:** golden-hour lighting, scanned CC0 materials and living vegetation with no tuning.
5. **Live editing:** saving the scene file updates the open view in under 1 s for local edits.
6. **Shareable:** `vastu share` writes one self-contained HTML file that runs on desktop and phone browsers.
7. **Proof:** every build can produce a contact sheet and a pass/fail check report.
8. **Portable output:** glTF 2.0 export that opens in Unreal (Python import + Movie Render Queue), Godot and Blender.

### Non-goals (MLP)
- No game runtime, gameplay scripting, physics gameplay, characters, multiplayer or editor UI.
- No exact NURBS/B-rep CAD, STEP or fillets (Phase 1).
- No cities, road networks or large-world streaming (Phase 2).
- No AI models in the core. Optional plugins come in Phase 4 and are never used for structural geometry.
- No cinematic film rendering (export to Unreal for that).

### Hard constraints
- **Pure Rust** for everything that ships. No third-party C/C++ is compiled or linked; missing parts are reimplemented in Rust (D1, §19.1).
- **Local and offline** after install; no network calls except optional, explicit asset downloads.
- **Runs on this class of machine:** an Apple M2 Max laptop with 32 GB (reference dev machine). It must also run on mid-range Windows/Linux GPUs, and the viewer on recent phones.

## 3. Users and jobs

| User | Job to be done | What they need from `vastu` |
|---|---|---|
| **AI agent** (Claude Code, Codex, …) | "Build the place the user described, correctly" | Schema; JSON output; precise errors with fix hints; fast rebuilds; machine checks; images it can inspect |
| **Human creator** (directs the agent) | "Show me the place; make it beautiful; let me share it" | Instant walkthrough; good looks by default; live edits; share file; simple measurements |
| **Downstream tools** (Unreal, Godot, Blender, web) | "Give me clean assets" | glTF 2.0 with PBR materials, LODs, real-world units, stable names |

### 3.1 Mestri, the builder agent
**Vastu** is the tool: deterministic, pure Rust, no AI inside. **Mestri** (Hindi/Urdu *mestri/mistri*, "master mason") is the **agent role** that uses it: any AI coding agent (Claude Code, Codex, …) operating under the Mestri guide. Vastu works without Mestri (people and scripts can drive it); Mestri is how agents drive it well.

| Aspect | Definition |
|---|---|
| **Form** | A versioned operating guide (`agents/mestri/MESTRI.md`) + a Claude Code subagent/skill definition (`agents/mestri/claude/`) + an `AGENTS.md` section for other agents. It is instructions and conventions, **not a model**. |
| **Job** | Turn a person's request ("Taj Mahal at golden hour by the river") into a verified, beautiful, shareable world, using only `vastu` commands and the scene format. |
| **Loop** | 1 clarify (dimensions, references, style) → 2 `vastu new`/edit `build.toml` → 3 `vastu build` → 4 `vastu check` → 5 `vastu preview` (inspect contact sheet) → 6 fix from diagnostics/patches → repeat 3–6 until green → 7 propose references (`--propose-refs`) for human approval → 8 `vastu share` / `export` → 9 report (checks, measurements, links). |
| **Inputs it relies on** | `vastu schema`, `vastu explain <code>`, JSON diagnostics with JSON Patch fixes, `vastu measure`, contact sheets, optional paired visual QA plugin. |
| **Guardrails** | Never approves or overwrites reference frames; never relaxes budgets or tolerances to make checks pass; never uses AI for structural geometry or inscriptions; cites sources for real-world dimensions and states which are estimated; stops and asks when a request conflicts with checks. |
| **Deliverable** | `build.toml` + check report + contact sheet + share file/export + a short summary of what was built, measured and assumed. |
| **Success metric** | Builds green within N iterations; zero human-reported "looks wrong" issues that checks should have caught (each becomes a new known-bad fixture). |

Distinct from Mestri: the **development swarm** in §16 builds Vastu itself. Mestri *uses* Vastu.

## 4. The lovable moments (product requirements)

| ID | Moment | Requirement | Acceptance |
|---|---|---|---|
| L1 | Seconds to first wow | `vastu new mughal_garden && vastu view` opens a walkable world | Under 10 s cold on the reference machine (M2 Max) |
| L2 | Beautiful by default | Default look preset: sun + sky + fog + scanned materials + tree sway + reflective water | Human approves the 3 template reference frames |
| L3 | Live editing | `vastu watch` rebuilds changed nodes and pushes them to open viewers | Under 1 s for a single-structure edit; under 5 s for a terrain edit |
| L4 | One file to share | `vastu share` → `world.html` with an embedded viewer + scene | Opens offline in Safari/Chrome desktop and iOS/Android; ≤ 60 MB for the Taj template |
| L5 | Watch it being built | `vastu replay` produces a timelapse (MP4 or in-viewer) from build events | 10–20 s clip, deterministic |
| L6 | Errors that teach | Every failure has a code, a location (file:line, node id), the cause and a suggested JSON patch | 100% of error codes documented with fix hints (§10.3) |
| L7 | Real-world truth | `vastu measure <id>` reports dimensions and checks against targets | ±1 cm on the Taj acceptance world |
| L8 | Proof it worked | `vastu check` → JSON report + `preview` contact sheet | Known-bad regression set detected (§13.3) |
| L9 | Starter worlds | Templates: `mughal_garden`, `medieval_town` (single square), `desert_canyon` | Each builds, passes checks and has approved references |
| L10 | Takes it anywhere | `vastu export --format glb` (+ Unreal import script) | Opens in Unreal 5.9 via its Python API; renders with Movie Render Queue |

## 5. User experience

### 5.1 Hero flow (the launch demo)
```bash
vastu new taj --template mughal_garden     # scaffolds build.toml, refs/, MESTRI.md pointer
cd taj
vastu watch &                              # builds, serves the viewer, rebuilds on save
vastu view                                 # opens the browser: walk / fly / orbit
# agent edits build.toml: dome height 24 -> 30; the viewer updates live
vastu measure dome                         # {"id":"dome","top_m":70.30,...}
vastu check                                # JSON report, exit code 0/1
vastu replay --out build.mp4               # timelapse of the world assembling
vastu share --out taj.html                 # single offline HTML, send to a phone
vastu export --format glb --out taj.glb    # to Unreal / Godot / Blender
```

### 5.2 Viewer controls
- **Desktop:** WASD + mouse (walk), F toggles fly, O orbit; scroll for speed; 1–9 jump to named cameras; M measure tool (click two points → distance in metres); H help.
- **Phone:** virtual joystick + look-drag; pinch zoom in orbit mode; camera list button.
- **Overlay:** world name, check status (green/red), FPS and triangle count (toggle with `~`).

## 6. CLI contract

### 6.1 Global rules
- `--json` is the default when stdout is not a terminal. A human table is printed when it is a terminal and `--json` is not set.
- stdout carries **only** the result document. Logs go to stderr, with `--log-format json` optional.
- **Exit codes:** `0` success; `1` checks failed; `2` invalid input (schema/parse); `3` build error; `4` environment error (GPU, IO); `5` internal bug.
- Every JSON document starts with `{"schema_version": 1, "command": "...", "ok": bool, ...}`.
- Commands are **idempotent**. Paths are relative to the world root. Units are SI (metres) unless a field says otherwise.

### 6.2 Commands
| Command | Purpose | Key flags | Output |
|---|---|---|---|
| `vastu new <dir> --template <t>` | Scaffold a world | `--list-templates` | Created files |
| `vastu schema` | Print the JSON Schema of the scene format | `--kind <structure-kind>` | JSON Schema |
| `vastu explain <code\|kind>` | Explain an error code or structure kind, with examples | | Markdown + JSON |
| `vastu validate` | Parse + schema + reference checks, no geometry | | Diagnostics |
| `vastu build` | Build the graph → `.vastu/out/` (meshes, materials, scene) | `--jobs N`, `--only <id>`, `--profile` | Nodes built/cached, timings, hashes |
| `vastu check` | Run all checks in `[checks]` + built-ins | `--update-refs` (human only), `--only <check>` | Check report |
| `vastu measure <id>` | Dimensions, bounds, areas, volumes | `--against <target>` | Measurements |
| `vastu preview` | Headless render of named cameras → PNGs + contact sheet | `--size WxH`, `--cameras a,b` | Image paths |
| `vastu view` | Serve the viewer at `http://127.0.0.1:<port>` and open the browser | `--no-open`, `--port` | URL |
| `vastu watch` | Build + serve + live reload on file change | `--port` | Event stream (JSON lines) |
| `vastu replay` | Build timelapse | `--out file.mp4\|.html`, `--seconds` | Output path |
| `vastu share` | Single self-contained HTML (viewer WASM + scene + textures) | `--quality tier1..tier3`, `--max-mb` | Path, size, contents |
| `vastu export` | glTF/GLB (+ adapters) | `--format glb\|gltf`, `--unreal-script` | Paths |
| `vastu doctor` | Environment check: GPU adapter, features, memory, cache | | Report |
| `vastu stats` | Triangle, memory, texture, node counts by id | | Table/JSON |

### 6.3 Example: `vastu check`
```json
{"schema_version":1,"command":"check","world":"taj","ok":false,
 "summary":{"passed":41,"failed":1,"skipped":0},
 "checks":[
  {"id":"bounds.finial.top","kind":"bounds","target":73.0,"actual":73.0,"tol":0.01,"pass":true},
  {"id":"boolean.mausoleum","kind":"boolean","pass":false,"code":"W-BOOL-001",
   "node":"mausoleum/openings[2]","source":"build.toml:41:3",
   "message":"cutter removes no material: it lies inside the wall volume",
   "fix":{"explain":"move the opening outward so it crosses the wall face",
          "patch":[{"op":"replace","path":"/structure/0/openings/2/depth_start","value":-1.0}]}},
  {"id":"budget.triangles","kind":"budget","value":2140331,"limit":3000000,"pass":true},
  {"id":"image.front","kind":"image","diff":0.011,"limit":0.02,"pass":true,"ref":"refs/approved/front.png"}],
 "timing_ms":{"check":410}}
```

## 7. Scene format (`build.toml`)

### 7.1 Conventions
- **File:** `build.toml`, starting with `format = 1`. The optional `[project]` and `[[revision]]` tables carry the project name, revision, status and dates (see BUILDINGS.md section 2.0).
- **Units:** metres; angles in degrees; colours in sRGB hex or linear RGB triples.
- **Frame:** right-handed, **Z up**, +Y north. Exporters convert to glTF (Y up) and Unreal (cm, left-handed) and record the conversion.
- **IDs:** every node has a unique `id` (`[a-z0-9_]+`), used by checks, errors, measure and live reload.
- **Determinism:** `world.seed` seeds every random choice. Node seeds derive from `hash(world.seed, node.id)`, so edits don't reshuffle unrelated nodes.
- **Composition:** `include = ["parts/chhatri.toml"]`; `[[prefab]]` defines reusable parameterised parts, instantiated with `use = "chhatri"` and parameters.

### 7.2 Top-level tables
| Table | Purpose |
|---|---|
| `[world]` | name, units, seed, origin (optional lat/long for sun position), look preset |
| `[look]` | sun (time of day, azimuth/elevation or date + location), sky, fog, exposure |
| `[terrain]` | size, resolution, base height, noise layers, pads (flattened areas), rivers, banks |
| `[[water]]` | surfaces (river, pool, canal) with level and material |
| `[[structure]]` | buildings and objects from kinds (§7.3) with modifiers (§7.4) |
| `[[prefab]]` | reusable parameterised structure groups |
| `[[scatter]]` | vegetation and props: along paths, in areas, on grids, with spacing/jitter |
| `[[path]]` | polylines/splines used by rivers, paths, scatter, cameras |
| `[[material]]` | overrides; defaults come from the library (`white_marble`, `red_sandstone`, `lawn`, …) |
| `[[camera]]` | named views (position + target or orbit), used by preview, viewer and checks |
| `[checks]` | bounds, budgets, image references, custom assertions |

### 7.3 Structure kinds (MLP)
| Kind | Parameters (main) | Notes |
|---|---|---|
| `box` | size, position, rotation | |
| `prism` | 2D outline (convex or concave), extrusion direction and depth | Concave outlines are triangulated properly (lesson from Unreal) |
| `lathe` | profile points or named profile (`onion`, `bulb`, `bell`, `cone`), segments | Domes, finials, columns, minarets |
| `sweep` | profile + path | Mouldings, railings, cornices |
| `octagon_hall` | half_width, chamfer, height | Common architectural footprint |
| `tower` | base radius, top radius, height, balconies[], cap | Minarets, towers |
| `kiosk` | columns, radius, dome profile | Chhatri-style pavilions |
| `wall` | path, height, thickness, crenellation | Garden and city walls |
| `stairs` | width, rise, run, count | |
| `group` | children[], transform | Composition |

### 7.4 Modifiers (applied in order, per structure)
| Modifier | Effect |
|---|---|
| `openings` | Cut arches/doors/windows: `pointed_arch`, `round_arch`, `rect`, with `face` selection (`all`, `north`, angle), width, spring, depth range |
| `frame_steps` | Stepped reveals around openings (outer→inner) |
| `hood` | Half-dome niche above the springing line |
| `band` | Decorative strip (inscription, inlay) along faces or opening frames |
| `panel` | Rectangular relief or inlay panel at a position |
| `array` | Repeat linearly/radially (`count`, `spacing`/`angle`) |
| `mirror` | Mirror across a plane |
| `union_with` / `subtract` | Explicit booleans with other nodes |

**Boolean policy:**
- Cutter sets are always **merged (self-union) before subtraction**.
- A cutter that removes nothing raises `W-BOOL-001`.
- A non-watertight result raises `E-BOOL-002`, naming the faces involved.

### 7.5 Checks
```toml
[checks]
bounds   = { finial = { top = 73.0, tol = 0.01 }, plinth = { size_xy = [95.5, 95.5], tol = 0.01 } }
budget   = { triangles = 3_000_000, memory_mb = 1500, textures_mb = 600, build_seconds = 60 }
image    = { cameras = ["front", "aerial"], refs = "refs/approved", max_diff = 0.02 }
assert   = ["watertight(mausoleum)", "inside(dome, plinth.footprint)", "distance(minaret_ne, minaret_nw) == 86 +- 0.01"]
```

### 7.6 Complete example
See Appendix A (the Taj Mahal acceptance world).

## 8. Architecture

### 8.1 Crates
```
vastu/
├── crates/
│   ├── vastu-core       ids, units, errors/codes, JSON report types, hashing (blake3), determinism utils
│   ├── vastu-schema     serde model of build.toml, JSON Schema (schemars), validation, includes/prefabs
│   ├── vastu-geom       mesh type, primitives, lathe/sweep/prism, arches, modifiers, booleans (csgrs), UVs, normals
│   ├── vastu-terrain    heightfields, noise, pads, rivers/banks, terrain meshing + LOD
│   ├── vastu-veg        procedural trees (space colonisation), leaf cards, impostors, scatter
│   ├── vastu-material   material library (CC0 scans), texture processing, tiling, compression
│   ├── vastu-build      build graph, scheduler (rayon), cache (.vastu/cache), event log for replay
│   ├── vastu-verify     bounds/measure, budgets, watertight, asserts, image diff (SSIM + perceptual)
│   ├── vastu-render     wgpu renderer shared by headless preview, native viewer and WASM viewer
│   ├── vastu-viewer     viewer app (native + wasm32/WebGPU, WebGL2 fallback), controls, measure tool
│   ├── vastu-serve      local HTTP + WebSocket server for view/watch (live patches)
│   ├── vastu-export     glTF 2.0/GLB writer, Unreal import script generator, share bundler
│   └── vastu-cli        clap commands, output formatting, exit codes
├── assets/library/       CC0 materials, HDRI-free sky params, look presets (versioned)
├── templates/            mughal_garden, medieval_town, desert_canyon
├── examples/taj/         acceptance world + approved refs
├── tests/                integration + golden + image regression
├── docs/DESIGN.md        this document
├── agents/mestri/        Mestri builder-agent guide (MESTRI.md) + Claude Code subagent/skill
└── AGENTS.md             guide for the development swarm (+ pointer to Mestri)
```

### 8.2 Data flow
```
build.toml ──parse/validate──► SceneModel ──plan──► BuildGraph (nodes: terrain, structure, scatter, material, look)
      │                                               │  each node: inputs hash → cached output (mesh/texture/scene chunk)
      │                                               ▼
      │                                       Built world (.vastu/out): meshes (+LOD), materials, instances, scene.json
      │                                               │
      ├──► check (verify) ◄───────────────────────────┤
      ├──► preview / replay (render, headless) ◄──────┤
      ├──► view / watch (serve → viewer) ◄────────────┤   live: changed node ids → binary patches over WebSocket
      └──► export / share (glTF, HTML bundle) ◄───────┘
```

### 8.3 Key dependencies (all Rust)
| Need | Crate(s) |
|---|---|
| Parse/serialise | serde, toml, serde_json, schemars |
| Math | glam (f32 render), f64 for construction/measurement |
| Booleans, robust geometry | csgrs / hypermesh (exact predicates). Measure compile time early (risk R3) |
| Triangulation, collision/measure | csgrs hypertri or earcutr; parry |
| Mesh optimisation, LOD | meshopt |
| Noise | noise |
| Parallelism | rayon |
| Hashing, cache | blake3 |
| GPU | wgpu (Metal/Vulkan/DX12/WebGPU/WebGL2) |
| Windowing (native viewer) | winit |
| WASM | wasm-bindgen, web-sys |
| Server | axum or tiny-http + tungstenite (local only) |
| glTF | gltf (read), custom writer or gltf-json |
| Images | image, fast_image_resize; KTX2 + texpresso (BCn); new pure-Rust ETC2/ASTC encoders (D2) |
| Video for replay | PNG frames; in-viewer HTML timelapse; MP4/WebM via rav1e (pure-Rust AV1) + pure-Rust muxer (D3) |
| CLI | clap |

### 8.4 Determinism rules
1. No wall-clock time or OS randomness in build paths. Seeds derive from `world.seed` + node id.
2. Stable iteration: no `HashMap` iteration in output order (use `BTreeMap` or sorted vectors).
3. Construction uses f64 math; output is quantised to f32 deterministically. Same input gives a **bit-identical** output hash on the same OS/arch, and an identical **semantic** hash across OS (CI compares both).
4. Parallel builds merge results in id order.
5. A build report includes `input_hash`, `output_hash` and the per-node hashes.

### 8.5 Performance and memory budgets (reference machine: M2 Max)
| Item | Budget |
|---|---|
| Cold build, Taj template | ≤ 60 s, ≤ 2 GB peak RSS |
| Warm rebuild after a single-structure edit | ≤ 1 s to viewer update |
| `validate` | ≤ 200 ms |
| Viewer (desktop, tier 3) | 60 fps at 1440p for the Taj template |
| Viewer (phone, tier 1) | 30 fps, ≤ 300 MB memory |
| Share file (Taj, tier 2) | ≤ 60 MB |
| Binary size (`vastu`) | ≤ 60 MB |

**Memory strategy:**
- Meshes are stored as compact indexed buffers (u32 indices, quantised attributes in output).
- Per-node arenas, freed after caching.
- Textures are streamed in mip levels.
- Instances (trees, chhatris) share meshes, so the world is never duplicated.

## 9. Subsystem designs

### 9.1 Geometry (`vastu-geom`)
- **Representation:** indexed triangle mesh with per-corner normals/UVs, material id per triangle, and node provenance (for error locations). Robust booleans go through csgrs; output is cleaned (weld, remove slivers, manifold check).
- **Primitives:** box, prism (ear-clipping/constrained triangulation: concave outlines are first-class), lathe (profile resampling with Catmull-Rom, pole handling), sweep (rotation-minimising frames).
- **Architecture helpers:** `pointed_arch(width, z0, spring, steps)` (equilateral Mughal arch), round/segmental arches, `frame_steps`, `hood` (sphere ∩ half-space), bands and panels as thin plates with UV-mapped ornaments.
- **Boolean pipeline:** collect cutters → self-union → subtract → validate (watertight, volume change > 0 per cutter) → report.
- **UVs:** world-space box projection in metres with per-material tile size (proven in the Blender/Unreal pipeline); planar UVs for bands/panels (so ornaments map once per panel).
- **Normals:** split by angle (default 32°; smooth for lathes).
- **LOD:** meshopt simplification at 50/25/10% with error metrics recorded; impostors for distant small instances.

### 9.2 Terrain and water (`vastu-terrain`)
- **Heightfield:** grid (default 2 m near, coarser LOD far); layers = base + fBm noise + ridges.
- **Pads:** flattened polygons with smooth falloff, auto-created under structures (no floating walls).
- **Rivers:** spline path, width and depth profile; bed + sloped banks; water surface at a set level. Sandy banks are assigned by height and slope.
- **Water rendering:** reflective PBR surface with animated normals (no single-layer water dependency, the lesson from Metal).
- **Materials:** automatic blend (grass/dry/sand by height, slope and noise) plus macro variation to break tiling (lesson from Unreal).

### 9.3 Vegetation (`vastu-veg`)
- **Trees:**
  - **Generator:** space-colonisation branching with species presets (`cypress`, `broadleaf`, `palm`, `shrub`).
  - **Foliage:** leaf-card clusters with an alpha-tested material.
  - **Distant trees:** impostors (octahedral billboards), so leaves never vanish at distance (lesson from PVE/Nanite).
- **Budgets:** each species has fixed triangle budgets per LOD. Instances share meshes; per-instance colour/scale variation is driven by seed.
- **Scatter:** along paths (spacing, offset, both sides), in areas (Poisson-disc), on grids (formal gardens), with exclusion zones.
- **Motion:** wind sway in the vertex shader (viewer only, not baked).

### 9.4 Materials and look (`vastu-material`)
- **Library:** versioned CC0 scanned materials. The initial set (white marble, red sandstone, paving, lawn, dry ground, sand, bark, foliage, water, gold) is shipped in-repo or fetched once with checksums (D4).
- **Ornament textures:** procedural generators (jali lattice, inlay vines, carved relief height → normal) ported from the R&D prototype's Python generators to Rust (tiny-skia).
- **Inscriptions:** real text + font input only (never generated script).
- **Look presets:** `golden_hour`, `midday`, `overcast`, `dusk`. Each sets sun, sky (analytic, e.g. Hosek-Wilkie or Preetham), fog, exposure and tone mapping (AgX-like).

### 9.5 Renderer (`vastu-render`), one renderer, three hosts
- **Hosts:** headless (preview/replay/check), native window (`view --native`), WASM in the browser (`view`, `share`).
- **Pipeline:**
  - forward+ PBR (metallic-roughness), cascaded shadow maps from the sun, analytic sky + aerial perspective fog;
  - screen-space ambient occlusion; reflections for water via screen-space + sky fallback; bloom; tone mapping;
  - alpha-tested foliage with wind; instancing; GPU frustum culling; LOD selection.
- **Quality tiers (auto from adapter limits):**
  - tier 1: phone/WebGL2;
  - tier 2: WebGPU laptop;
  - tier 3: desktop. Higher-end GI comes later (Phase 8).
- **Determinism for checks:** fixed exposure, fixed time, fixed sampling. Image regression uses tier 3 headless only.

### 9.6 Viewer, live reload, share
- **Viewer** = `vastu-render` + controls + overlay + measure tool. It is compiled to native and to `wasm32-unknown-unknown`.
- **Live reload:**
  - `watch` debounces file events (50 ms) and rebuilds the affected subgraph;
  - it pushes `{"type":"patch","nodes":[...]}` plus binary mesh/texture chunks over WebSocket;
  - the viewer swaps buffers without reloading, and the camera stays put.
- **Share:** an HTML file with the inlined WASM viewer + compressed scene (meshes quantised, KTX2/PNG textures) as base64 chunks. It runs with no server or network. A size report lists the biggest contributors.

### 9.7 Replay (`vastu-build` event log)
- Each node build emits events (`started`, `mesh_ready`, `cut_applied`, `scatter_batch`).
- `replay` maps events to an animation timeline: terrain rises → river carves → structures extrude → openings cut → trees grow → lights come on.
- Output is an in-viewer timelapse (HTML) or a PNG sequence/MP4 (D3).

## 10. Errors and diagnostics

### 10.1 Diagnostic structure
```json
{"code":"E-SCHEMA-004","severity":"error","node":"dome","source":"build.toml:58:9",
 "message":"profile 'onion' needs max_radius > 0","fix":{"explain":"set max_radius","patch":[...]},
 "docs":"vastu explain E-SCHEMA-004"}
```

### 10.2 Principles
- Never fail silently. A step that produces nothing is a warning; one that produces invalid output is an error.
- Every code has an explanation, an example and a fix hint (`vastu explain <code>`).
- Patches are RFC 6902 JSON Patch against the parsed TOML, so agents can apply them mechanically.

### 10.3 Initial error code families
| Prefix | Area | Examples |
|---|---|---|
| `E-SCHEMA` | Parse/schema/reference | unknown field, bad unit, missing id, duplicate id |
| `E-GEOM` / `W-GEOM` | Construction | degenerate profile, self-intersecting outline, zero-thickness |
| `E-BOOL` / `W-BOOL` | Booleans | cutter removes nothing (W-BOOL-001), non-watertight result (E-BOOL-002) |
| `W-FLOAT` | Placement | structure floating above or buried in terrain |
| `E-BUDGET` | Budgets | triangles/memory/texture/build-time over limit |
| `E-IMAGE` | Image regression | diff above limit; missing reference |
| `E-ENV` | Environment | no GPU adapter, missing feature, cache unwritable |

## 11. Export
- **glTF 2.0 / GLB:**
  - metres, Y-up;
  - PBR metallic-roughness;
  - `KHR_texture_transform` where needed and `KHR_materials_emissive_strength`;
  - `EXT_mesh_gpu_instancing` for scatter;
  - node names = ids; extras carry `vastu` provenance and target dimensions.
- **Unreal adapter:** generates an Unreal Python script (import, materials by name, Nanite on, place instances, cameras → Level Sequence) so Movie Render Queue can render a film headlessly.
- **Godot/Blender:** plain glTF plus a small import note.

## 12. Optional plugins (Phase 4 interface, defined now)
- **Process plugins** communicate over stdio JSON-RPC and declare capabilities, e.g. `material.generate`, `texture.upscale`, `qa.visual_compare`.
- **Off by default;** enabled per world in `[plugins]`. Outputs are cached and hashed like any node.
- **Policy:** plugins may change **surfaces, props and QA opinions** only. They may never change structural geometry or dimensions, and never produce inscriptions.
- **Proven candidates from the evaluation:**
  - StableMaterials (materials);
  - Real-ESRGAN (upscaling);
  - Qwen2.5-VL via Ollama, **paired comparisons only** (3/3 in tests; single-image questions scored 4/6).

## 13. Testing, verification and CI

### 13.1 Test layers
| Layer | Tooling | Gate |
|---|---|---|
| Unit | cargo test | Every PR |
| Property tests (geometry invariants: watertight, volume monotonic under cut, measured = specified) | proptest | Every PR |
| Golden files (scene → mesh hashes, check reports) | insta-style snapshots | Every PR; updates need review |
| Schema fuzzing (parser, validator) | cargo-fuzz | Nightly |
| Determinism (same input → same hash, ×3 runs; cross-OS semantic hash) | custom | Every PR (single OS), nightly (macOS/Linux/Windows) |
| Image regression (tier-3 headless renders vs approved refs, SSIM + perceptual diff) | custom | Every PR touching render/geom/material |
| Performance and memory budgets (§8.5) | criterion + RSS sampling | Nightly; PR if over by > 10% |
| Viewer smoke (WASM build, headless browser loads share file) | wasm-pack + headless Chrome | Every PR touching the viewer |

### 13.2 Reference approval
- **Only the human approves references:** `vastu check --update-refs` is refused in CI and needs an interactive confirmation.
- **Agents propose:** `vastu preview --propose-refs` writes candidates and a side-by-side sheet for human review.

### 13.3 Known-bad regression set (from this project)
- Uncut central arch (flat facade).
- Concave panel filled in (inlay covering an arch).
- Trees losing leaves at distance.
- Placeholder/grey material on water.
- Floating walls above the ground.

Each has a fixture world that must **fail** the relevant check.

## 14. Security and privacy
- Local only. The server binds to 127.0.0.1, uses random ports and no auth beyond localhost; `share` files make no network calls.
- No telemetry.
- Asset fetching (if any) is explicit, checksum-verified and from a pinned list.
- `include` cannot escape the world root (path canonicalisation).
- Plugins run as separate processes with explicit enablement.

## 15. Milestones (MLP ≈ 8–10 weeks)

| Week | Milestone | Exit criteria |
|---|---|---|
| 1 | **M0 Skeleton** | Workspace, CI, crate stubs, JSON report types, error codes, `schema`/`validate`/`doctor` working |
| 2–3 | **M1 Geometry + build** | Primitives, lathe/prism/sweep, arches, modifiers, boolean pipeline, build graph + cache, glTF export; Taj **structures** pass bounds checks |
| 3–4 | **M2 Terrain, water, vegetation** | Pads, river, banks, auto-materials; cypress + broadleaf with LOD/impostors; scatter; budgets |
| 4–5 | **M3 Renderer + preview** | Headless wgpu PBR + shadows + sky + fog + water + foliage; contact sheets; image regression; references approved for Taj |
| 5–7 | **M4 Viewer, live reload, share** | WASM viewer (WebGPU + WebGL2), controls, measure tool, `watch` patches under 1 s, `share` HTML under 60 MB |
| 7–8 | **M5 Lovable polish** | Look presets, 3 templates, `replay`, `explain`, **Mestri guide + subagent** (validated: Mestri builds each template from a one-line request to green checks), error fix hints for all codes |
| 8–10 | **M6 Hardening** | Known-bad set fails correctly, cross-OS determinism, perf budgets met, Unreal adapter renders via Movie Render Queue, launch demo recorded |

**MLP acceptance (all must pass):**
1. The Taj acceptance world (Appendix A) builds in ≤ 60 s and ≤ 2 GB, with all bounds within ±1 cm.
2. `check` passes on Taj and fails correctly on every known-bad fixture (§13.3).
3. `new mughal_garden && view` gives a walkable world in under 10 s; live edits under 1 s.
4. `share` HTML (≤ 60 MB) runs on desktop Safari/Chrome and one iOS + one Android phone.
5. GLB opens and renders in Unreal 5.9 through its Python API + Movie Render Queue.
6. A human approves the 3 template reference frames as "beautiful by default".

## 16. Agent swarm plan

### 16.1 Roles
| Role | Count | Owns |
|---|---|---|
| Architect agent | 1 | Crate interfaces (`vastu-core` types, schema, build graph API), ADRs, interface PR review |
| Integration/CI agent | 1 | CI, merge queue, determinism/image/perf gates, release builds |
| Workstream agents | 8 | One workstream each (below) |
| Human owner | 1 (10–15 h/week) | Scope, schema sign-off, reference approval, device testing, final merges of interface changes |

### 16.2 Workstreams (parallel after M0)
| WS | Scope | Depends on |
|---|---|---|
| WS1 Schema + CLI | `vastu-schema`, `vastu-cli`, explain/validate, JSON reports | M0 |
| WS2 Geometry core | Mesh type, primitives, lathe/prism/sweep, UVs, normals, LOD | M0 |
| WS3 Booleans + architecture | csgrs integration, cutter pipeline, arches/frames/hoods/bands/panels | WS2 mesh type |
| WS4 Terrain + water | Heightfields, pads, rivers, terrain materials | M0 |
| WS5 Vegetation | Tree generator, impostors, scatter | WS2 mesh type |
| WS6 Renderer | wgpu PBR pipeline, shadows, sky, water, foliage, headless capture | M0 |
| WS7 Viewer + serve + share | WASM viewer, controls, measure, WebSocket patches, share bundler | WS6 |
| WS8 Verify + export | Measure, budgets, asserts, image diff, glTF writer, Unreal adapter | WS2, WS6 |

### 16.3 Rules for agents
1. Small PRs (≤ 600 lines changed). Each carries tests and, if it touches rendering, preview images.
2. Interfaces in `vastu-core` and `vastu-schema` change only through the architect agent + human sign-off.
3. No new dependency without a licence check (MIT/Apache/BSD/zlib/0BSD only; no GPL in shipped code) and a compile-time note.
4. Every user-visible failure path gets an error code + fix hint + test.
5. Don't update references, change budgets or add a C/C++ dependency without human approval.
6. `AGENTS.md` is the operating manual: build, test, and the definition of done per workstream.

### 16.4 Effort (from the estimate)
About 8–10 weeks calendar for 10 agents at about 16 effective hours/day, i.e. **≈ 9k–11k agent-hours**, plus the human's 10–15 h/week. Compute cost = agent-hours × current price per agent-hour.

## 17. Risks and mitigations
| ID | Risk | Mitigation |
|---|---|---|
| R1 | Parallel agents diverge in style and interfaces | Architect agent owns interfaces; golden tests; small PRs; merge queue |
| R2 | Booleans: performance or robustness on complex cutters | Self-union cutters; exact predicates (csgrs); per-structure booleans (never whole-world); profiling fixtures |
| R3 | csgrs compile time/size (very large crates observed) | Spike in week 1: build time + binary size; fallback is a trimmed fork, or only the needed sub-crates |
| R4 | WebGPU availability on phones | WebGL2 fallback tier from day one |
| R5 | Share file size | Quantisation, texture tiers, instance reuse, size report, `--max-mb` |
| R6 | "Beautiful by default" is subjective | Human-approved references early (M3); look presets tuned against them |
| R7 | Image regression flakiness | Fixed exposure/time/samples, tier-3 headless only, tolerances per camera |
| R8 | No hardware ray tracing on the dev Mac | Out of MLP scope; Phase 8 needs NVIDIA/AMD test machines |
| R9 | Pure-Rust gaps (ETC2/ASTC encoders, Zstd/Basis encoders, exact CAD features, Luau VM) | Reimplement from specs (§19.1); schedule as dedicated workstreams; until then, ship the capable subset (BCn, AV1, mesh booleans, WASM scripting) |

## 18. Future directions (after MLP)
| Phase | Theme | Highlights | Key acceptance |
|---|---|---|---|
| 1 | Architecture+ | truck B-rep for exact curved parts, fillets, STEP; architectural grammars (facades, bays, mouldings); SVG/PDF dimensioned drawings | Facade grammar reproduces 3 reference buildings within ±1 cm |
| 2 | Cities and worlds | Road graphs, parcels, building generators, districts, tiling and streaming, navmesh | 4 km² city builds ≤ 10 min, streams at 60 fps (tier 3) |
| 3 | Quality tiers everywhere | Device probe, automatic tier selection, compression, mobile-first share | Same world passes tier-1 phone and tier-3 desktop budgets |
| 4 | Optional AI plugins | Materials, upscaling, paired visual QA, AI props (scaled, materialised, never structural) | Plugin outputs cached/deterministic per seed; policy enforced |
| 5 | Live runtime | Bevy-based runtime, physics (rapier), JSON-RPC control surface (bevy_remote-style), record/replay | Agents drive input and inspect state; replay hash-identical |
| 6 | Game layer | Sandboxed WASM gameplay scripts (wasmtime), characters/animation, interactions, save/load, packaged builds | Three sample games pass scripted playtests |
| 7 | Multiplayer + platform | Visit-together (shared links) → authoritative servers (lightyear) → accounts/publishing (private beta) | 50 players/server; create → publish → join end to end |
| 8 | High-end rendering | Virtual geometry, ray-traced GI (needs RT hardware), cinematic sequencer + film output | Budgets on NVIDIA/AMD; image regression on RT tier |

## 19. Decisions (owner, 2026-12-17)
| ID | Decision | Outcome |
|---|---|---|
| D1 | Language policy | **Pure Rust everywhere.** No third-party C/C++ is compiled or linked into `vastu`. Missing capabilities are **reimplemented in Rust** (§19.1). |
| D2 | Texture compression | **Pure Rust:** KTX2 container, BCn via a pure-Rust encoder (e.g. `texpresso`). Mobile formats (ETC2/ASTC) get a **new pure-Rust encoder** (work item). Supercompression uses pure-Rust codecs (e.g. `lz4_flex`, `miniz_oxide`) until a pure-Rust Zstd/Basis encoder exists. |
| D3 | Replay video | In-viewer HTML timelapse + PNG frames by default. **MP4/WebM via pure-Rust AV1 (`rav1e`) + a pure-Rust muxer.** No ffmpeg dependency. |
| D4 | Material library | Ship a small core set (~150 MB) in the repo; fetch extras once with checksums. |
| D5 | Project licence | PolyForm Noncommercial 1.0.0 with commercial licences from ElephantClock (from 21 December 2026; MIT/Apache-2.0 before). Dependencies stay permissive. |
| D6 | Name | **Vastu** for the tool (CLI `vastu`, crates `vastu-*`); **Mestri** for the builder agent that drives it (§3.1). |

### 19.1 "Pure Rust" in practice
- **Allowed below Rust:** the operating system and its graphics drivers (Metal, Vulkan loader, DirectX, WebGPU in browsers), reached through Rust crates (`wgpu`, `winit`). These can't be avoided and aren't linked third-party code.
- **CI gate:** `cargo deny` + a script that fails the build if any dependency is a `*-sys` crate, uses `cc`/`cmake` in a build script, or links a C/C++ library. The allowed list covers OS frameworks only.
- **Reimplement, cleanly:** missing pieces are written in Rust **from public specifications and papers** (clean-room). Code is **not** ported from incompatibly licensed projects (e.g. OpenCascade is LGPL; Sculta is GPL), and proprietary software is **not** decompiled. Reading permissive (MIT/Apache/BSD/0BSD) code for ideas is fine, with attribution where code is adapted.

| Capability | Pure-Rust route | Status |
|---|---|---|
| GPU, windowing, WASM | wgpu, winit, wasm-bindgen | Existing crates |
| Mesh booleans, triangulation | csgrs/hypermesh (exact predicates), meshopt (Rust port) | Existing; spike R3 |
| Exact CAD (NURBS B-rep, fillets, STEP), Phase 1 | Build on `truck`; **reimplement** missing parts from papers/specs (tangent-face booleans, fillets, STEP AP242 subset) | **New work (largest)** |
| Physics, Phase 5 | rapier, parry | Existing |
| Gameplay scripting, Phase 6 | WASM on wasmtime/cranelift (Rust); optionally a **Luau-compatible VM written in Rust** from the public language spec | wasmtime existing; Luau-in-Rust is new work |
| Fonts and inscriptions | ttf-parser, rustybuzz (shaping, incl. Arabic), tiny-skia | Existing |
| Images, 2D/SVG | image, resvg, tiny-skia | Existing |
| Texture encoders | texpresso (BCn); **new** ETC2/ASTC encoders | Partly new work |
| Video (replay) | rav1e (AV1) + pure-Rust MP4/WebM muxing | Existing |
| Compression | miniz_oxide, lz4_flex; pure-Rust Zstd encoder later | Existing / partial |
| Networking, Phase 7 | lightyear, quinn (QUIC; pure-Rust crypto backend required) | Check crypto backend |
| Local server | axum/hyper (no TLS needed for localhost) | Existing |

### 19.2 Name candidates (decided: Vastu + Mestri)
Checked 2026-12-17 against crates.io and GitHub Rust repo names. **Trademark and domain checks are still needed.**
| Name | Meaning | crates.io | Rust repos with that name |
|---|---|---|---|
| **Vastu** | Sanskrit: "site, dwelling"; Vastu Shastra, the classical science of architecture | free | 0 |
| **Sthapati** | Sanskrit: master architect/builder in Vastu tradition | free | 1 |
| **Shilpa** | Sanskrit: craft, art, sculpture | free | 2 |
| **Mistri** | Hindi/Urdu: master mason, craftsman | free | 3 |
| **Terrene** | "of the earth, earthly" | free | 1 |
| **Worldsmith** | one who forges worlds | free | 5 |
| **Charbagh** | the Mughal four-part garden (the Taj layout) | free | 0 |
| `vastu` | "world compiler" (working name) | free | 26 |
| Taken/crowded: keystone, plinth, cairn, kiln, quarry, mason, orrery | | taken | many |

---

## Appendix A: Taj Mahal acceptance world (abridged)
```toml
[world]
name = "taj"
units = "m"
seed = 42
look = "golden_hour"
origin = { lat = 27.1751, lon = 78.0421 }      # sun position from date/time

[look]
date = "2026-03-21"
time = "17:30"

[terrain]
size = [3000, 3000]
resolution = 2.0
base_height = -0.05
pads = [{ id = "complex_pad", polygon = [[-152, -376], [152, -376], [152, 56], [-152, 56]], falloff = 300 }]
river = { path = "yamuna", width = 300, depth = 4.5, bank = 50, water_level = -1.5 }

[[path]]
id = "yamuna"
points = [[-1200, 260], [-400, 320], [400, 250], [1200, 300]]

[[prefab]]
id = "chhatri"
params = ["s"]
structures = [
  { kind = "kiosk", columns = 8, radius = "3.7*s", height = "4.4*s", dome = "onion", dome_height = "6.3*s", finial = "gold" },
]

[[structure]]
id = "plinth"
kind = "box"
size = [95.5, 95.5, 7]
material = "white_marble"
openings = [{ kind = "pointed_arch", face = "all", array = { count = 21, spacing = 4.2 }, width = 2.6, z0 = 1.6, spring = 4.4, depth = [-1.0, 0.45] }]

[[structure]]
id = "mausoleum"
kind = "octagon_hall"
half_width = 28.5
chamfer = 12
z0 = 7
height = 26
material = "white_marble"
pishtaq = { faces = "cardinal", width = 24, height = 31.5, projection = 0.6 }
openings = [
  { id = "iwan", kind = "pointed_arch", face = "cardinal", width = 16, z0 = 8, spring = 22, depth = [-2, 5],
    frame_steps = [{ width = 17.4, depth = 0.25 }, { width = 16.7, depth = 0.48 }], hood = { radius = 6.6, center_depth = 3 } },
  { id = "side_alcoves", kind = "pointed_arch", face = "cardinal", offsets = [-14.3, 14.3], levels = [0, 11], width = 3.6, z0 = 9, spring = 17, depth = [-1, 2.2], hood = {} },
]
bands = [{ id = "calligraphy", around = "iwan", width = 1.25, text_file = "inscriptions/south.txt", font = "fonts/thuluth.ttf" }]
panels = [{ id = "spandrels", above = "iwan", material = "pietra_dura" }]

[[structure]]
id = "dome"
kind = "lathe"
profile = "onion"
base = [0, 0, 40]
height = 24
max_radius = 14.9
material = "white_marble"

[[structure]]
id = "minaret_ne"
kind = "tower"
position = [43, 43, 7]
base_radius = 3.1
top_radius = 2.35
height = 32
balconies = [16, 27, 39]
cap = { use = "chhatri", s = 0.62 }
mirror = ["x", "y"]

[[scatter]]
id = "cypress_rows"
species = "cypress"
along = ["canal_north", "canal_south"]
both_sides = true
offset = 13.5
spacing = 9
height = [9.5, 11]

[[camera]]
id = "front"
position = [0, -199, 2.9]
target = [0, 0, 35]

[[camera]]
id = "aerial"
position = [235, -330, 165]
target = [0, -80, 0]

[checks]
bounds = { finial = { top = 73.0, tol = 0.01 }, plinth = { size_xy = [95.5, 95.5], tol = 0.01 }, mausoleum = { half_width = 29.1, tol = 0.01 } }
budget = { triangles = 3_000_000, memory_mb = 2000, build_seconds = 60, share_mb = 60 }
image  = { cameras = ["front", "aerial"], refs = "refs/approved", max_diff = 0.02 }
assert = ["watertight(mausoleum)", "watertight(plinth)", "distance(minaret_ne, minaret_sw) == 121.62 +- 0.01"]
```
*(Abridged: gate, mosque/jawab, garden paths, canals and broadleaf scatter follow the same patterns. The full file is part of milestone M1.)*

## Appendix B: lessons carried over from the Blender/Unreal prototypes
| Lesson (observed) | Design response |
|---|---|
| Overlapping coplanar cutters were skipped silently by booleans | Self-union cutters; W-BOOL-001 when a cutter removes nothing |
| Fan-triangulated extrusions filled concave outlines | Proper constrained triangulation for `prism` |
| Leaves vanished at distance (Nanite foliage) | Impostor LODs with leaf-area preservation; image regression fixture |
| Single Layer Water failed on Metal | Portable PBR water; per-tier feature probe |
| Floating walls above lowered terrain | Automatic terrain pads under structures; W-FLOAT |
| Material compile errors without messages | Every failure path has a code and fix hint |
| Async/opaque tool behaviour (PVE export) | Synchronous, cached, progress-reporting build graph |
| Visual bugs caught only by looking at frames | Contact sheets + image regression + optional paired vision QA |
| Dimensions verified ad hoc | `bounds`/`assert` checks as part of every build |
