# Buildings with engineering plans (track design)

**Goal:** an agent or a person describes a home or building in `build.toml`, and Vastu produces a realistic 3D model **and** coordinated engineering deliverables: architectural drawings, plumbing and drainage, electrical, HVAC, schedules, quantities, IFC and DXF. Every rule is checked and every number is traceable.

> **Engineering responsibility.** Vastu produces design and coordination drawings and proves them against the rule packs you choose. Drawings used for permits or construction must be reviewed and stamped by a licensed engineer in the relevant jurisdiction. Vastu never claims code compliance for a rule whose status is not `verified`.

The shared contract is the [`vastu-bim`](../crates/vastu-bim/src/lib.rs) crate. Every component reads and writes those types. Changes to it need lead approval.

## Status

Phases A and B are built. Phases C to E are not started.

- **Building compiler and villa:** `examples/villa/` is the [VILLA-SPEC](VILLA-SPEC.md) section 2 reference villa: a 30 × 25 m plot with a 20 × 14 m G+1+roof villa, a detached men's majlis, a service block and front-fence utility rooms. It has 40 rooms on 6 levels, and services as model elements (53 fixtures, 283 devices, 55 equipment items, 57 circuits).
- **Drawings:** 17 sheets (site plan, ground, first and roof plans, majlis annex, service block and utility room plans, 2 sections, 4 elevations, and room, door, window and fixture schedules). Output is one PDF, plus an SVG and a DXF per sheet. The DXF opens in FreeCAD.
- **IFC4:** the villa export passes IfcOpenShell schema and rule validation with 0 issues.
- **Bill of quantities:** GFA summary, slabs, walls by type and level (net of openings), doors, windows, finishes, fixtures and devices. Output is CSV and XLSX. These are estimates. Do not use them for tender without a quantity surveyor's review.
- **Rule packs:** `vastu check` runs the packs a world names. `rules/generic.toml` has 20 generic good-practice checks; `rules/uae-ad-villa.toml` holds the Abu Dhabi villa values from VILLA-SPEC (unverified). The villa passes both packs: 393 pass, 0 fail. Results are advisory, not verified. `--strict-rules` makes a failed rule fail the check. No code compliance is claimed.

Commands, run from a world folder such as `examples/villa/`:

```bash
vastu drawings [--file PATH] [--out .vastu/drawings] [--format pdf,svg,dxf] [--sheet ID] [--date]
vastu export --format ifc [--out villa.ifc]
vastu boq [--format csv,xlsx]
vastu check [--strict-rules]
```

Next: C (plumbing and drainage), then D (electrical) and E (HVAC, clashes, full villa acceptance). The UAE rule pack values stay unverified until checked against their sources.

## 1. Pipeline

```
build.toml ──► vastu-schema (parse, validate, spans)
           ──► vastu-bim::Building (semantic model)
                 ├─► building compiler ─► vastu_mesh::Scene (realistic 3D: layered walls, slabs, glass, frames)
                 ├─► services: route + size networks (plumbing, drainage, power, lighting, HVAC)
                 ├─► rules: rule packs ─► checks in the `vastu check` report
                 ├─► drawings: plans, sections, elevations, services plans, risers, single-line, schedules
                 │      └─► PDF sheet set, SVG, DXF
                 ├─► IFC4 (ISO 10303-21 text)
                 └─► BOQ (CSV, then XLSX)
```

Commands: `vastu build` and `vastu check` as today, plus `vastu drawings [--format pdf,svg,dxf] [--sheet id]`, `vastu export --format ifc`, and `vastu boq [--format csv,xlsx]`.

## 2. `build.toml` syntax (buildings)

All lengths are in metres. Plan points are `[x, y]`. Ids are snake_case.

### 2.0 File header: format, project and revisions

Every file starts with the format number. It is optional (missing means 1); a number above 1 is an error telling you to update Vastu, and a number below 1 is also an error. The `[project]` block and the `[[revision]]` list are optional and feed the drawing title blocks, the BOQ and worker headers and the IFC header. Nothing reads the clock: the dates are the ones you write.

```toml
format = 1

[project]
name     = "Dar Al Yasmin"
revision = "B"
status   = "for-review"      # preliminary | for-review | for-permit
date     = "2026-12-20"      # YYYY-MM-DD

[[revision]]
id   = "A"
date = "2026-12-19"
note = "First issue"

[[revision]]
id   = "B"
date = "2026-12-20"
note = "Structure added"
```

- `[project].name` is the project name. `[world].name` is the fallback when there is no `[project]`; if both are given and differ, `[project].name` wins and `W-PROJECT-001` warns. `[world]` keeps `look` and `seed`.
- Without `[project]`, sheets print revision `A`, status `preliminary` and the fixed default date. Without `date`, the date of the current revision is used, and `--date` on `drawings` and `worker` overrides either.
- Revision ids must be unique, `[project].revision` must be one of them when the list exists, and dates must be real `YYYY-MM-DD` days.
- Status `for-construction` (also `construction`, `ifc`, `issued-for-construction`) is rejected: construction issue needs a licensed engineer's stamp, which is outside Vastu.
- Every sheet's title block prints the revision, status and date and a small revision table (the latest four rows). The BOQ and worker files carry `PROJECT` header rows and the IFC header and `IfcProject` description carry the revision.
- The file is named `build.toml`; commands take `--file <PATH>` (short `-f`) to name another. The old name `world.toml` still works when no `build.toml` exists and prints `W-FILE-001`; `--world` stays as a hidden alias.

```toml
[[level]]
id = "ground"
name = "Ground floor"
elevation = 0.0
height = 3.6          # floor to floor

[[wall_type]]
id = "ext_300"
name = "External 200 block, 50 insulation, render"
external = true
layers = [
  { material = "render",     thickness = 0.020, function = "finish" },
  { material = "block",      thickness = 0.200, function = "structure" },
  { material = "insulation", thickness = 0.050, function = "insulation" },
  { material = "plaster",    thickness = 0.015, function = "finish" },
]

# A polyline wall expands to segments ext_g_1, ext_g_2, …; a single segment uses `from` / `to`.
[[wall]]
id = "ext_g"
level = "ground"
type = "ext_300"
path = [[0, 0], [18, 0], [18, 14], [0, 14]]
closed = true

[[room]]
id = "majlis"
level = "ground"
name = "Majlis"
use = "majlis"
boundary = [[0, 0], [6.5, 0], [6.5, 5.5], [0, 5.5]]   # on wall centrelines
ceiling_height = 3.3

[[door]]
id = "d_entrance"
wall = "ext_g_1"
offset = 9.0           # from the wall segment's start to the door centre
width = 1.6
height = 2.6
operation = "double"
opens_into = "entrance"

[[window]]
id = "w_majlis_1"
wall = "ext_g_1"
offset = 3.0
width = 2.0
height = 1.8
sill = 0.6
operation = "sliding"

[[slab]]
id = "slab_first"
level = "first"
outline = [[0, 0], [18, 0], [18, 14], [0, 14]]
holes = [[[7, 6], [10, 6], [10, 11], [7, 11]]]   # stair opening
thickness = 0.25

[[stair]]
id = "main_stair"
from = "ground"
to = "first"
kind = "dog_leg"
origin = [7.6, 6.2]
direction = 90
width = 1.2
risers = 20
going = 0.28

[[roof]]
id = "roof"
level = "roof"
outline = [[0, 0], [18, 0], [18, 14], [0, 14]]
kind = { kind = "flat", fall = 0.01, parapet_height = 1.1 }

# Services
[[fixture]]
id = "wc_master"
room = "master_bath"
kind = "wc"
position = [15.2, 12.9]
rotation = 180

[[device]]
id = "s_majlis_1"
room = "majlis"
kind = { kind = "socket", amps = 13, gangs = 2 }
position = [0.2, 2.0]
height = 0.3

[[equipment]]
id = "db_ground"
level = "ground"
kind = { kind = "distribution_board", ways = 24, main_rating_a = 100 }
position = [8.5, 0.4, 1.5]

[[circuit]]
id = "c_majlis_sockets"
board = "db_ground"
way = 3
purpose = "sockets"
protective_device_a = 20
devices = ["s_majlis_1", "s_majlis_2"]

[[system]]
id = "cold_water"
kind = "cold_water"
source = "tank_roof"
route = "auto"          # the router builds nodes and segments; explicit nodes and segments also allowed

[rules]
packs = ["generic"]     # later: ["generic", "uae"]

[[sheet]]
id = "A-101"
title = "Ground floor plan"
paper = "A1"
scale = 100
view = { kind = "plan", level = "ground", cut_height = 1.2 }
```

## 3. Building compiler (architecture → realistic 3D)

- **Walls:** each segment becomes a solid of its type's total thickness, centred on its centreline. Corners are mitred or butt-joined automatically (L, T and X junctions) without overlaps. Layers are kept as separate material slots, so sections show the build-up. Doors and windows cut openings with reveals.
- **Doors and windows:** frames, leaves, glass (a real glass material, transparent in the renderer), sills and lintels, and swing direction for drawings.
- **Slabs, roofs, parapets and stairs:** stairs come from the corrected `stairs` builder (dog-leg and L-shaped), with landings and balustrades.
- **Interior realism:** floor finishes per room, skirting, ceiling height, and a furniture and fixture library (WC, basin, shower, kitchen counters, beds and sofas as simple accurate blocks).
- **Node ids:** `wall/<id>`, `door/<id>`, `window/<id>`, `room/<id>` (floor finish), `slab/<id>`, `stair/<id>`, `fixture/<id>`, `device/<id>`, `equipment/<id>`, `pipe/<system>/<segment>`, `cable/<circuit>`, `duct/<system>/<segment>`. Measure, check and the viewer use these.

## 4. Services

- **Plumbing and drainage:**
  - fixtures connect to cold- and hot-water supply and to drainage;
  - the router proposes orthogonal routes in walls, floors and shafts, and the agent can override any run;
  - sizing uses fixture or loading units from the rule pack;
  - drainage keeps a minimum fall, venting and stack rules apply;
  - outputs are pipe sizes, lengths and fittings.
- **Electrical:**
  - devices are grouped into circuits on boards;
  - checks cover connected load against protective device rating, cable sizing (current capacity and voltage drop from the rule pack), diversity at the board, and RCD and earthing flags;
  - outputs are cable lengths along routes, the single-line diagram and the board schedule.
- **HVAC:**
  - room cooling loads by a documented simplified method (area, orientation, glazing, occupancy, all from the rule pack);
  - split or ducted units, refrigerant and condensate routes, duct sizing by velocity.
- **Coordination:** clash detection between structure, pipes, ducts and cable trays, with clearances from the rule pack.

Status (crate `vastu-services`, preliminary: requires MEP engineer design and stamp):
- Systems with `route = "auto"` are routed during the build. Terminals come from element kinds (or a system's `terminals`); a system may have several `sources` and is then a forest.
- One shared router works on 100 mm grids per ceiling void, roof and below ground. Columns and footings block; walls are crossed at right angles; vertical runs use `[[shaft]]`s (by purpose) or external-wall risers on on-grade floors. Gravity runs fall at the rule-pack soil or waste fall.
- `vastu check` reports the network checks (`W-SVC-*`, `E-SVC-*`) in an advisory `services` section; `.vastu/out/services.json` holds the networks.
- 3D: one merged mesh per system per level (`pipe/<system>/<level>`, `duct/...`, `cable/...`); preview them with `vastu preview --camera services_cutaway --only pipe/,duct/,cable/,equipment/`.
- Sizing, loads, drawings, IFC and BOQ of the networks are later tasks (see the module docs).

## 5. Rule packs (generic first, then UAE)

Rule packs are data files: `rules/<pack>.toml`, which load into `vastu_bim::RulePack`.

```toml
id = "generic"
name = "Generic engineering defaults"
version = "0.1"

[values."stair.riser_max"]
value = 0.19
unit = "m"
description = "Maximum riser height, private stair"
source = "engineering default"
status = "default"

[[checks]]
id = "stair.riser"
applies_to = "stair:*"
expr = "riser <= $stair.riser_max"
message = "Riser too high for a private stair."
```

- Every value carries a **source** and a **status**: `default`, `unverified` or `verified`. Workers never type code thresholds from memory as `verified`. UAE values start as `unverified` with clause references, and a person marks them `verified` after checking the source.
- The check report lists each check's rule id, value, source and status. Drawings carry a note listing any unverified rules used.

## 6. Drawings and outputs

- **Drawing IR:** a 2D vector model with layers, line weights, line types, hatches, text, dimensions, tags, symbols and title blocks. Plans come from a horizontal cut through the 3D model plus symbolic overlays (door swings, fixture and device symbols, service runs).
- **Writers:**
  - **SVG** first;
  - **PDF** (multi-sheet, ISO paper, title block, scale bar, north arrow);
  - **DXF** (ASCII, with layers per discipline).

  Text uses a single-stroke CAD font (Hershey). No font file needs a licence decision.
- **IFC4:** IfcProject, IfcSite, IfcBuilding, IfcBuildingStorey, IfcSpace, IfcWall (with material layer sets), IfcSlab, IfcRoof, IfcStair, IfcDoor and IfcWindow. For services: IfcFlowTerminal, IfcPipeSegment, IfcCableSegment, IfcDuctSegment and IfcDistributionSystem. It's written directly as STEP text from the public schema. No LGPL or GPL code is ported.
- **BOQ:**
  - wall areas by type and layer, slab and roof areas and volumes, and counts of doors, windows, fixtures and devices;
  - pipe lengths by size and material, fittings, cable lengths by size, and duct lengths and areas.
  - CSV first, XLSX later.

## 7. Acceptance project: a G+1 UAE-style villa (`examples/villa/`)

The villa follows the brief in [VILLA-SPEC section 2](VILLA-SPEC.md#2-reference-villa-brief).

| Level | Rooms |
|---|---|
| Ground (FFL +0.90, 4.0 m) | Entrance foyer, formal living (women's majlis), family living, dining, kitchen, preparation pantry, laundry to the service yard, parents' suite (bedroom, lobby, step-free bathroom), maid's room and bathroom, powder room, store, lift shaft provision, hall and stair |
| First (FFL +4.90, 3.8 m) | Master bedroom with bathroom and walk-in wardrobe, bedrooms 2 to 4 each with a bathroom, family lounge, linen store, hall and stair |
| Roof (+8.70) | Stair head, screened plant zone (8 condensers, 2 × 2,500 L tanks, booster pump, 2 solar water heaters), shaded terrace, renewables reserve, parapet 1.80 m, fall 1:60 |
| Majlis annex (+0.30) | Men's majlis, WC and wash, pantry; on the street fence |
| Service block (+0.15) | Driver's room and bathroom, general store, pump room; on the east boundary |
| Site (0.00) | Plot 30 × 25 m, 2.40 m boundary wall, 5.5 m vehicle and 1.2 m pedestrian gates, electrical intake room and waste store on the fence, 3-car carport, gas cage, service yard, rear garden |

**The villa is done when:**
1. `vastu build` and `vastu check` are green with the `generic` pack. The checks cover:
   - room areas and minimum dimensions, ceiling heights, door clear widths;
   - stair riser and going;
   - every fixture connected to supply and drain, drain falls at or above the minimum;
   - no open ends, no clashes;
   - circuit loads within ratings, voltage drop within limit.
2. `vastu drawings` produces a PDF set: site plan, ground and first floor plans, roof plan, 2 sections, 4 elevations, plumbing and drainage plans, an electrical layout per floor, single-line diagrams, and door, window, fixture and circuit schedules.
3. `vastu export --format ifc` produces a file that opens in a BIM viewer, with storeys, spaces, walls, openings and service elements. `vastu drawings --format dxf` opens in a CAD tool with layers.
4. `vastu boq` produces quantities that reconcile with the model, tested.
5. A realistic walk-through (`vastu view`) and a replay, with glass, frames, interior finishes and furniture blocks.

## 8. Phases

| Phase | Scope |
|---|---|
| A | Contract (`vastu-bim`), stairs fix, openings in path walls, building compiler (levels, layered walls, rooms, slabs, roofs, doors and windows with glass), villa architecture |
| B | Drawing IR plus SVG, PDF and DXF; plans, sections, elevations and schedules; IFC export; BOQ |
| C | Plumbing and drainage networks, router, sizing, checks, drawings |
| D | Electrical: circuits, loads, cable sizing, layouts, single-line diagram |
| E | HVAC loads, units and ducts, clash detection, UAE rule pack (unverified until checked), full villa acceptance |
