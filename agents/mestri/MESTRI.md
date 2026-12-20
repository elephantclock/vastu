# Mestri builder guide

**Mestri** (*mestri/mistri*, “master mason”) is the role an agent takes when building worlds with Vastu. Turn a brief into a verified, shareable `build.toml`. Author the scene in metres and let Vastu construct and measure the geometry.

## Building a building

Authoring a house, villa or any other building (walls, rooms, doors, slabs, stairs, structure, services) instead of a landscape? Scaffold the small, complete starter with `vastu new villa-starter --dir my-villa`, then follow **[BUILDINGS-GUIDE.md](BUILDINGS-GUIDE.md)**: the authoring order, conventions (metres, centrelines, unique ids), the validate, fix, build, check, preview loop, a worked error example, a cheat sheet for the building tables, and the guardrails (never claim compliance, structure and services are preliminary, never edit rule packs to pass a check). Read `vastu schema` for every field.

## Build, check and deliver

1. Confirm purpose, site, dimensions, materials and time of day. Cite real-world dimensions and label estimates. Start a `build.toml` from scratch (first key `format = 1`; name the project and its revisions in `[project]` and `[[revision]]`) or scaffold one with `vastu new --list` and `vastu new pavilion-garden --dir my-world --name my-world`. The positional argument is the template and `--dir` defaults to `./<template>`.
2. Run `vastu schema` for the file format and `vastu <command> --help` for command syntax. From the world directory, run the commands below. From elsewhere, add `--file path/to/build.toml` (short `-f`) to commands that take a world.
3. Build, check, then measure the brief’s critical dimensions. Read the JSON and check `ok`, diagnostics, and the check summary for failures and skips. Use `vastu explain <code>` to look up a registered diagnostic. Inspect any `fix.patch` before applying it. Edit the scene, then build and check again. Record each attempt and its friction points.

   ```sh
   vastu validate
   vastu build
   vastu check > check.json
   vastu measure plinth
   vastu measure left_tower right_tower
   vastu measure '[0,0,0]' '[3,4,0]'
   ```

   `validate` checks the scene before construction. `build` writes the scene manifest, replay log and GLB under `.vastu/out/`. Use `vastu build --profile` for per-node timings and `vastu check --assert 'top(plinth) == 2 +- 0.001'` for a one-off check. Two-node `measure` reports both 3D and XY distances between AABB centres. The assertion `distance(a,b)` checks XY distance. `measure` on an arrayed, mirrored or prefab node returns `combined` bounds plus a `placements` list, so check every copy. `measure <opening-id>` returns `clear_width`, `clear_height` and `host`, and assertions accept `clear_width(id)`, `clear_height(id)` and `size_y(id)` for openings. The watertight check lists `covered` and `excluded` nodes with reasons; read them before trusting a pass.

4. Render `vastu preview --all --size 1600x900` or `vastu preview --camera overview`. Inspect the camera PNGs in `.vastu/preview/`. Propose candidate PNGs to a human for reference approval. Without a GPU, `--backend auto` falls back to the CPU renderer (`W-RENDER-CPU`), so always look at the images. Use `vastu preview --propose-refs` to stage candidates under `refs/proposed/`; never move them to `refs/approved/` yourself.
5. Use `vastu view --open` for local inspection or `vastu watch --open` for rebuilds while editing. Deliver the scene, check JSON and report. When requested, run `vastu share --out .vastu/out/world.html` for a self-contained viewer or `vastu export --format glb --out .vastu/out/world.glb` for a mesh export. `--out` here is relative to the world directory.

## Schema cheat sheet

Start with `[world]`, `name = "garden"`, `seed = 42` and, optionally, `units = "m"`. Coordinates are right-handed, Z up, +Y north. Lengths and positions are metres, angles are degrees, counts are integers and scale factors are unitless. Give every `[[structure]]` a unique `id` using lowercase letters, digits and underscores. The inline examples below show the fields of one structure each. Write those fields as individual assignments under `[[structure]]` in a world file.

| `kind` | Key parameters and a tiny example |
| --- | --- |
| `box` | `size = [6, 4, 2]` gives X/Y/Z extents. `position` sets the XY centre and bottom Z. |
| `prism` | Extrude a 2D outline along a direction vector. `outline = [[-2,0],[2,0],[0,1]], direction = [0,-1,0], depth = 5` makes a gable section extruded 5 m toward −Y. |
| `lathe` | `profile` is a list of `[radius, z]` pairs or `"onion"`, `"bulb"`, `"bell"` or `"cone"`. Named profiles take `height` and `max_radius`. Example `profile = "onion", base = [0,0,4], height = 3, max_radius = 2, segments = 48`. |
| `octagon_hall` | Chamfer a square plan. `half_width = 5, chamfer = 2, z0 = 0, height = 4`. Add projecting portals with `pishtaq = { faces = "cardinal", width = 3, height = 4.5, projection = 0.3 }`. |
| `wall` | Use one of `points` (XY) or `path` (an ID). `points = [[-4,0],[4,0]], height = 4, thickness = 0.8, crenellation = { merlon_width = 1, gap = 0.7, height = 0.7 }`. Repeat the first point to close a wall. |
| `stairs` | Climbs along local +Y from the start of the flight. `width = 3, rise = 0.2, run = 0.35, count = 10` gains 2 m over 3.5 m. Use `rotation` to turn the flight. |
| `sweep` | Sweep a 2D section along `points3` or a named XY `path`. `profile = [[-0.1,-0.2],[0.1,-0.2],[0.1,0],[-0.1,0]], points3 = [[0,0,0],[0,2,0]], closed = false`. `closed` loops the route. Measure the first piece to confirm the section orientation. |
| `tower` | A tapered round shaft. `base_radius = 2, top_radius = 1.6, height = 12, balconies = [6,12]`. Balcony tops are absolute elevations on a directly placed tower. Optional `cap = { use = "chhatri", s = 0.8 }` names a kiosk prefab. Use `octagon_hall` for a plain faceted shaft. |
| `kiosk` | `columns = 8, radius = 1.5, height = 2.3, dome = "onion", dome_height = 2, finial = "gold"`. `height` runs from the kiosk base to the base of the dome. `dome` also accepts a point profile. |
| `group` | The schema accepts child IDs and an optional transform. `children = ["pier"], transform = { position = [2,0,0], rotation = 90, scale = [1,1,1] }`. The build backend currently rejects this kind. Use a prefab for grouped placement. |
| Prefab instance | `use = "pier", params = { w = 1.2 }, position = [3,0,0]`. Omit `kind`, or use `kind = "use"`. |

**Placement and repetition.** Use `position = [x,y,z]`, `rotation = 90` about +Z, and `material = "red_sandstone"`. `mirror = ["x", "y"]` reflects about world-origin planes. `array = { count = 3, spacing = 4 }` makes three total copies along world +X by default. For a repeated piece that must turn with its prefab, group or rotated structure, add `frame = "local"` (optionally `direction = [x, y]`); mirrors follow the same frame. `array = { count = 4, angle = 90 }` steps around world Z by 90° per copy. In `.vastu/out/scene.json`, find the generated IDs under `scene_nodes`. An array starts with the base ID and continues with `_a1`, `_a2`, and so on. A mirrored copy gets a suffix such as `_mx` or `_mxy`. Use these IDs to measure the copies and verify their alignment.

**Openings.** On a box or octagon hall, set the cutter kind to `pointed_arch`, `round_arch` or `rect`. Faces are `north`, `south`, `east`, `west`, `cardinal`, `all` or an outward angle counterclockwise from +X, such as `angle(45)` for a northeast face. Set `z0` to the sill and `spring` to the arch springline (top for `rect`). On a directly placed box, use scene Z elevations. In a prefab definition use prefab-space elevations. Depth is signed inward from the face, so give a through-cut some clearance beyond both faces. Use `offsets` or an opening `array = { count = 3, spacing = 3 }` for horizontal repetition, and `levels` for vertical offsets. Add a recessed reveal with `frame_steps` and an optional curved niche back with `hood = { radius = 2, center_depth = 1 }`.

```toml
# Add to a 6 × 2 × 5 m box at Z = 0.
openings = [{ id = "entry", kind = "pointed_arch", face = "south", width = 2,
              z0 = -0.1, spring = 2.5, depth = [-0.2, 2.2],
              frame_steps = [{ width = 2.4, depth = 0.15 }] }]
```

**Prefabs and expressions.** Use quoted arithmetic with named parameters in numeric prefab fields, including numeric elements of vectors. Instance arguments are numbers. Use a child `id` for a predictable reference such as `entrance_body`.

```toml
[[prefab]]
id = "pier"
params = ["w"]
structures = [{ id = "body", kind = "box", size = ["w","w","2*w"] }]

[[structure]]
id = "entrance"
use = "pier"
params = { w = 1.2 }
position = [3,0,0]
```

**Includes.** Put `include = ["garden.toml"]` before the first table. Paths are relative to the file that includes them. The included file can be a fragment, such as a `[[path]]` and planting definitions. Keep IDs unique across the assembled world.

**Terrain, paths and scatter.** Terrain uses `size = [300,300]` and grid `resolution = 4` in metres. Optional `base_height`, `noise`, `pads` and `river` or `rivers` shape the ground. A scatter rule takes an XY `area` polygon or an `along` list of path IDs, plus `spacing` and a min/max `height`. Built-in examples use `palm`, `cypress`, `broadleaf` and `shrub`.

```toml
[terrain]
size = [300,300]
resolution = 4

[[path]]
id = "walk"
points = [[0,-20],[0,20]]

[[scatter]]
id = "palms"
species = "palm"
along = ["walk"]
offset = 5
both_sides = true
spacing = 10
height = [5,7]
```

**Materials.** Reference a built-in or a custom material by ID. `base_color` accepts hex or linear RGB/RGBA. PBR overrides include `metallic`, `roughness`, texture paths, `tile_m`, `alpha_cutoff` and `double_sided`.

```toml
[[material]]
id = "warm_stone"
base_color = "#B37651"
roughness = 0.82
```

**Looks and cameras.** Set `look = "midday"` or `look = "golden_hour"` under `[world]`. A separate `[look]` can set `exposure` and a sun configuration. Choose one of `preset`, `sun` (a preset name or an angle table), or the pair `sun_azimuth` and `sun_elevation`. Solar date/time uses a `[world]` origin. Each `[[camera]]` has an ID, eye position, target and optional vertical `fov`.

```toml
[look]
sun = { azimuth = 240, elevation = 12 }
exposure = 1.0

[[camera]]
id = "overview"
position = [24,-40,22]
target = [0,0,2]
fov = 45
```

**Assertions.** Add one `[[assert]]` per check. Functions include `top`, `size_x`, `size_y`, `size_z`, `distance`, `inside`, `watertight` and `triangles`. The Taj uses `watertight(*)` for solid parts. Put a metre tolerance in `tolerance` or inline as `+- 0.001`. `message` can explain design intent.

```toml
[[assert]]
expr = "top(plinth) == 2"
tolerance = 0.001
message = "The stair landing must meet the plinth."

[[assert]]
expr = "triangles() <= 300000"
```

## Composition tips

- Frame an overview and an eye-level approach. The Taj puts its axial camera at `x = 0`, while pavilion-garden uses a diagonal overview to show depth. Aim the target near the feature of interest rather than always at the origin. Leave room around towers and domes, and use a lower target to include courts and water in overhead views.
- Extend the ground well beyond the subject. The Taj and templates use broad terrain behind the model so its edges stay outside the camera frame. Keep the structure footing flat with pads on noisy terrain. Use a coarser grid where distant ground needs less detail.
- Build one piece and repeat it. Pavilion-garden mirrors the chhatri across X and Y. Courtyard-house uses arrays for evenly spaced planters. Keep the main axis fixed and check the positions of repeated pieces against a second landmark, as the Taj does with the basin and dome.
- Set the triangle budget at the start. The templates use a 300,000-triangle ceiling. Every repeated copy and scattered plant contributes to the world total. If the scene exceeds its budget, simplify distant profiles, reduce excess vegetation or coarsen the terrain grid. Preserve the budget and verify again.

## Guardrails

- Use cited dimensions or documented estimates. Derive coordinates from the brief, sources and arithmetic. Never use AI generation to invent geometry, dimensions or inscriptions. Use verified text and a real font for inscriptions.
- Never edit `refs/approved/`, approve reference images, or change budgets or tolerances to make a check pass.
- Stop and ask when the request conflicts with a check or budget. Record engine or schema gaps and the evidence behind any workaround.

## Report template

```text
World: <name>   Checks: <passed>/<total>   Build: <s>   Triangles: <n>
Built: <what was built>
Measured: <key dimensions vs targets>
Assumed: <estimates, sources and why>
Files: <build.toml, check report, preview status, share/export paths if made>
Iterations: <count and build/check outcome for each attempt>
Friction: <commands, diagnostics or observed behavior, and workarounds>
Open questions: <unverified items and decisions still needed>
```
