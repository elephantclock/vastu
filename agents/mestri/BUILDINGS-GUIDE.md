# Building a building with Vastu: the Mestri guide for houses

This is the companion to [`MESTRI.md`](MESTRI.md) for agents that author a **building** (walls, rooms, doors, slabs, stairs, structure and services) instead of a landscape. Everything here is checked by `vastu validate`, `vastu build` and `vastu check`, so you can learn it by running it.

> **Guardrails.** Vastu output is preliminary and not for construction: it needs review and stamp by a licensed engineer. Never say a design "complies". The rule packs are advisory and unverified, and structure and services are labelled preliminary. Never edit a rule pack (`rules/*.toml`), a budget or a tolerance to make a check pass. Fix the building, or stop and tell the human which rule you think is wrong and why.

## 1. Start from the starter

```sh
vastu new villa-starter --dir my-villa      # a small, complete G+1 house
cd my-villa
vastu validate && vastu build && vastu check --strict-rules
```

`villa-starter` is 11 rooms on two floors, with a stair, roof, structure, fixtures, services, sheets and cameras. It validates, builds in about a second and passes `vastu check --strict-rules` with 0 failures. Read `build.toml` top to bottom: every table has a short comment. The big reference is `examples/villa` (40 rooms, split across include files). For every field and enum, run `vastu schema` (JSON Schema for `build.toml`); do not guess field names, because unknown fields are errors (`E-SCHEMA-002`, with a "did you mean" hint).

## 2. Authoring order

Write the file in this order. Each step only refers to things from earlier steps, so `vastu validate` can tell you what is missing.

1. **Project, site and plot.** `format = 1`, `[project]`, `[[revision]]`, `[world]`, `[rules] packs`, `[site]` (plot polygon, street edge, soil) and one `[[site.building]]` outline.
2. **Levels.** `[[level]]` with `elevation` (finished floor level) and `height` (floor to floor), lowest first. Add a `roof` level for the parapet and a `site` level for outdoor items.
3. **Wall types.** `[[wall_type]]` layers inside to outside. The layer thicknesses add up to the wall thickness.
4. **Walls.** One closed `path` for the external walls, then partitions with `from` and `to`, all on wall centrelines.
5. **Rooms.** `[[room]]` boundaries follow the wall centrelines. `use` decides which rules apply.
6. **Doors and windows.** `wall` plus `offset` along that wall from its start to the opening centre.
7. **Slabs, roof and stairs.** Floor slabs (with `holes` for the stair), a roof with `fall` and parapet, and `[[stair]]`.
8. **Structure.** `[structural] auto = true`. Vastu places columns, beams and footings. You do not draw them.
9. **Fixtures, devices and equipment.** `[[fixture]]` in rooms, `[[device]]` (lights, sockets, detectors), `[[equipment]]` (boards, tanks, panels), `[[shaft]]` for vertical runs.
10. **Systems and circuits.** `[[system]]` with `route = "auto"`, then `[[circuit]]` for power.
11. **Sheets and cameras.** `[[sheet]]` for drawings, `[[camera]]` for previews.

## 3. Conventions that matter

- **Units and axes.** Metres everywhere, degrees for angles. x east, y north, z up. Put the origin at the south-west plot corner and the street to the south, so plans read like a drawing.
- **Elevations.** A level's `elevation` is its finished floor level (FFL) above the plot datum. A stair's `risers` times the riser height must equal the floor-to-floor height (starter: 20 x 0.17 = 3.40 m).
- **Centrelines.** Walls, rooms and slabs are on centrelines. A door `offset` runs along its wall segment from the segment start to the door centre. A closed path wall `ext_g` becomes `ext_g_1`, `ext_g_2` ... in path order (starter: south, east, north, west).
- **IDs are unique across the whole model**, including every included file. A duplicate is `E-SCHEMA-006`. We hit this on the villa: `sd_` was used for both smoke detectors and supply diffusers. Use one prefix per kind and keep it: walls `g_` and `f_` (level) plus a coordinate, doors `d_`, windows `w_`, lights `l_`, sockets `s_`, switches `sw_`, smoke detectors `sd_`, heat detectors `hd_`, call points `mcp_`, sounders `snd_`, diffusers `df_`, isolators `iso_`, boards `db_`, tanks `tank_`, fixtures by kind (`wc_`, `basin_`, `sink_`, `fd_`), shafts `shaft_`, circuits `c_`, sheets `A-` (architecture), `S-` (structure), `M-` (services).
- **Include files for large models.** Put `include = ["site.toml", "services.toml"]` before the first table. Split by discipline (site, interiors, services, hvac) once a file passes a few hundred lines. Paths are relative to the including file. Errors point at the right file and line.
- **Materials.** Stock keys need no declaration; anything else needs a `[[material]]` (an unknown key is `E-MAT-001`).

## 4. The loop

```sh
vastu validate                         # structure of the file, ids, references, openings
vastu explain E-SCHEMA-004             # what a code means and how to fix it
vastu build                            # geometry, structure and services (writes .vastu/out/)
vastu check --strict-rules             # design asserts, rule packs, watertight; fails on a rule failure
vastu preview --all                    # PNGs in .vastu/preview/: LOOK at them
vastu drawings && vastu boq && vastu worker && vastu export --format ifc
```

1. **Validate and fix by code.** Read `diagnostics`: `code`, `source.file` and `line`, `message` and `fix`. If `fix.patch` is a non-empty JSON Patch, inspect it and apply it; otherwise follow `fix.explain`. Look the code up with `vastu explain`. Change one thing, rerun.
2. **Build.** Fix geometry errors the same way.
3. **Check with `--strict-rules`.** `rules.failures` lists each failed rule with `element`, `measured` and `limit`. Services findings (sockets per room, detector coverage, head, clashes) are in `.vastu/out/services.json` under `findings`, `fire.findings` and `report.clash.clashes`. Treat every `E-` finding as a bug to fix; read the `W-` ones and record them in your report.
4. **Preview and look.** A passing check does not mean the building looks right. Open the PNGs. A camera whose id ends in `_cutaway` clips everything above its target height.
5. **Deliver.** Drawings, quantities, site documents and IFC. Every output carries the "Not for construction" note.

### Worked example: an opening that does not fit

Say you move the main door to `offset = 12.5` on `ext_g_1`, a segment only 12 m long.

```json
{"code": "E-SCHEMA-004", "node": "d_main", "source": {"file": "build.toml", "line": 232},
 "message": "opening extends beyond wall 'ext_g_1'",
 "fix": {"explain": "Move or resize the opening so its full width and height fit the host.", "patch": []}}
```

The code names the node (`d_main`) and the file and line. The patch is empty, so read the explanation: the opening needs `offset - width/2 >= 0` and `offset + width/2 <= wall length`. Set `offset = 5.4` (with `width = 1.2`) and validate again. The same pattern fixes a typo: `unknown field 'widht', did you mean 'width'?` (`E-SCHEMA-002`) is fixed by renaming the key.

A rule failure reads the same way. `bathroom.wc` ("Bathroom or WC has no water closet fixture", measured 0, limit 1) on element `wc` told us the starter needed a WC and a basin in every bathroom, and `kitchen.sink` wanted a sink. Add the fixtures (never loosen the rule) and check again.

## 5. Schema cheat sheet for the building tables

These snippets are copied from `templates/villa-starter/build.toml`, so they are valid as written. Run `vastu schema` for every field and enum value.

**Level and wall type.**

```toml
[[level]]
id = "ground"
name = "Ground floor"
elevation = 0.45
height = 3.4

[[wall_type]]
id = "partition"
name = "200 block partition, plastered both faces"
layers = [
  { material = "plaster", thickness = 0.015, function = "finish" },
  { material = "block", thickness = 0.20, function = "structure" },
  { material = "plaster", thickness = 0.015, function = "finish" },
]
```

**Wall.** A closed `path` makes one wall per side; `from` and `to` make one segment.

```toml
[[wall]]
id = "ext_g"
type = "external"
level = "ground"
path = [[4, 6], [16, 6], [16, 15], [4, 15]]
closed = true

[[wall]]
id = "g_x8"
level = "ground"
type = "partition"
from = [8, 6]
to = [8, 15]
```

**Room.** `use` is one of `entrance`, `living`, `dining`, `family`, `kitchen`, `pantry`, `bedroom`, `master_bedroom`, `maid_room`, `bathroom`, `wc`, `laundry`, `store`, `corridor`, `stair`, `lobby`, `garage`, `plant`, `balcony`, `terrace`, `roof`, or `{ other = "name" }`.

```toml
[[room]]
id = "living"
name = "Living room"
level = "ground"
use = "living"
boundary = [[4, 6], [8, 6], [8, 11], [4, 11]]
ceiling_height = 2.8
```

**Door and window.** `operation` for doors: `single_left`, `single_right`, `double`, `sliding`, `pocket`. For windows: `fixed`, `casement`, `sliding`, `top_hung`.

```toml
[[door]]
id = "d_living"
wall = "g_x8"
offset = 2.5
width = 1.0
height = 2.4
operation = "single_right"
opens_into = "living"

[[window]]
id = "w_living_s"
wall = "ext_g_1"
offset = 2.0
width = 1.6
height = 1.4
sill = 0.9
operation = "casement"
panes = 2
```

**Slab (with a stair opening), roof and stair.** `holes` cuts the stair well. Stair rules for the pack: riser 0.18 m or less, going 0.28 to 0.32 m, at most 14 risers per flight, width and landing 1.2 m or more.

```toml
[[slab]]
id = "slab_first"
level = "first"
outline = [[4, 6], [16, 6], [16, 15], [4, 15]]
holes = [[[8.115, 10.6], [10.685, 10.6], [10.685, 14.7], [8.115, 14.7]]]
thickness = 0.2

[[roof]]
id = "roof"
level = "roof"
outline = [[4, 6], [16, 6], [16, 15], [4, 15]]
thickness = 0.055
material = "roof_membrane"
kind = { kind = "flat", fall = 0.0167, parapet_height = 1.2 }

[[stair]]
id = "main_stair"
kind = "dog_leg"
from = "ground"
to = "first"
origin = [10.0, 10.6]
direction = 90
width = 1.2
risers = 20
going = 0.29
landing_depth = 1.2
material = "marble_floor"
```

**Structural.** One table; Vastu does the design (preliminary, spans up to `span_limit` metres).

```toml
[structural]
auto = true
span_limit = 6
```

**Fixture, equipment and device.** Fixture `kind`: `wc`, `basin`, `shower`, `bathtub`, `bidet`, `shattaf`, `kitchen_sink`, `dishwasher`, `washing_machine`, `floor_drain`, `ablution`. Equipment `kind` is a table such as `{ kind = "water_tank", litres = 2000 }`. Device `kind` is a table such as `{ kind = "light", watts = 18 }`.

```toml
[[fixture]]
id = "wc_bath"
room = "bath"
kind = "wc"
position = [11.245, 12.0]
rotation = 90

[[equipment]]
id = "db_main"
level = "ground"
room = "store"
kind = { kind = "distribution_board", ways = 12, main_rating_a = 100 }
position = [5.0, 11.2, 1.5]
rotation = 0

[[device]]
id = "s_living_1"
room = "living"
kind = { kind = "socket", amps = 13, gangs = 2 }
position = [4.3, 7.6]
height = 0.45
load_w = 200
```

**System and circuit.** `route = "auto"` lets Vastu route and size the network. A system is `cold_water`, `hot_water`, `drainage`, `vent`, `rainwater`, `power`, `lighting`, `data`, `hvac_supply`, `hvac_return`, `refrigerant`, `condensate` or `fire_alarm`.

```toml
[[system]]
id = "cold_water"
kind = "cold_water"
name = "Cold water from the roof tank"
source = "tank_roof"
route = "auto"

[[circuit]]
id = "c_lights"
board = "db_main"
way = 1
purpose = "lighting"
protective_device_a = 10
devices = ["l_living", "l_hall_g", "l_kitchen"]
cable = { kind = "cable", cores = 3, csa_mm2 = 1.5 }
```

**Shaft.** Pipes and cables cross floors only through a shaft or a declared hole.

```toml
[[shaft]]
id = "shaft_p1"
outline = [[10.95, 14.3], [11.4, 14.3], [11.4, 14.7], [10.95, 14.7]]
from = "ground"
to = "roof"
purpose = "plumbing"
```

**Sheet and camera.** Sheet `view.kind` is `plan`, `section`, `elevation`, `services_plan`, `riser_diagram`, `single_line` or `schedule`.

```toml
[[sheet]]
id = "A-101"
title = "Ground floor plan"
paper = "A2"
scale = 50
view = { kind = "plan", level = "ground", cut_height = 1.2 }

[[sheet]]
id = "A-201"
title = "Section through the stair"
paper = "A2"
scale = 50
view = { kind = "section", from = [9.4, -1], to = [9.4, 18] }

[[sheet]]
id = "M-101"
title = "Services plan, ground floor"
paper = "A2"
scale = 50
view = { kind = "services_plan", level = "ground", systems = ["cold_water", "drainage", "power", "fire_alarm"] }

[[camera]]
id = "aerial_cutaway"
position = [8, -10, 20]
target = [10, 10, 4.6]
fov = 45
```

## 6. What the starter's check run looks like

`vastu check --strict-rules` on the starter: 0 rule failures, no `E-` service findings. Expect warnings about water head (`W-PLB-002`, no booster pump modelled), low demand (`W-ELE-009`) and drainage passing through slabs and ground beams (`W-CLS-002`, `W-CLS-005`, sleeve approvals). They are advisory: record them, do not hide them.

## 7. Report template for a building

```text
Building: <name>   Levels: <n>   Rooms: <n>   Rules: <pass>/<fail> (packs: ...)
Built: <what was authored>
Checks: validate / build / check --strict-rules results; service E- findings (must be 0); W- findings listed
Looked at: <preview images viewed and what you saw>
Assumed: <dimensions, sources; anything not in the brief>
Not claimed: compliance, structural adequacy, MEP adequacy (all preliminary, need a licensed engineer)
Files: <build.toml and includes, drawings, boq, worker, ifc paths>
```
