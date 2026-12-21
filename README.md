<p align="center">
  <img src="site/assets/vastu-banner.svg" alt="Vastu: AI agent tool for architecture, engineering and construction (AEC), UAE first" width="100%">
</p>

<p align="center">
  <a href="https://www.elephantclock.ae/vastu/"><b>Website</b></a> ·
  <a href="docs/DESIGN.md"><b>Design</b></a> ·
  <a href="docs/ROADMAP.md"><b>Roadmap</b></a> ·
  <a href="https://github.com/users/elephantclock/projects/1"><b>Project board</b></a> ·
  <a href="CONTRIBUTING.md"><b>Build with us</b></a> ·
  <a href="https://github.com/elephantclock/vastu/discussions"><b>Discussions</b></a>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-early-C29B40">
  <img alt="language" src="https://img.shields.io/badge/100%25-Rust-2D3628">
  <img alt="license" src="https://img.shields.io/badge/license-PolyForm%20Noncommercial-913D3D">
  <img alt="agents welcome" src="https://img.shields.io/badge/AI%20agents-welcome-C06E3F">
</p>

# Vastu

**AI agent tool for architecture, engineering and construction (AEC). UAE first.**

Your AI agent describes a building as text. Vastu turns it into everything needed to build it: a checked 3D model, a full drawing set (architecture, structure, plumbing, electrical, fire alarm, HVAC), an IFC (BIM) model, a preliminary structure and coordinated services, a bill of quantities, rule-check results that engineers can review and stamp, and the site documents crews work from: bar bending schedules, pour cards, setting-out and sleeve schedules. We start in the UAE, with UAE rule packs and a reference villa, then move to compounds, communities and cities. **Mestri** is the builder agent. Stewarded by [ElephantClock](https://elephantclock.ae), Abu Dhabi.

> **Vastu output is not for construction.** Drawings, models and quantities need review and stamping by a licensed engineer. Rule packs are advisory and unverified; no code compliance is claimed.

<p align="center"><a href="https://www.elephantclock.ae/vastu/assets/villa-film.mp4"><img src="site/assets/villa-film-poster.jpg" alt="Play the film: the example UAE villa built stage by stage, then a walk through its rooms, rendered by Vastu" width="100%"></a></p>

<p align="center"><b><a href="https://www.elephantclock.ae/vastu/assets/villa-film.mp4">▶ Watch the film (1 min 22 s, narrated)</a></b>: the villa built stage by stage from bare plot to landscaping, then a walk through its rooms. Every frame is rendered by Vastu from one text file.</p>

## Built for AI agents

Any AI coding agent can design a building with Vastu, including free tiers and local models. The agent writes text; Vastu does the geometry, the engineering checks and the outputs, and tells the agent exactly what to fix.

1. **Start from a house.** `vastu new villa-starter --dir my-villa` writes a small, complete two-storey house (11 rooms, structure, services, 5 sheets) with every table commented.
2. **Follow the guide.** [agents/mestri/BUILDINGS-GUIDE.md](agents/mestri/BUILDINGS-GUIDE.md): the order to write a building in, conventions, a worked error fix and a cheat sheet. `vastu schema` lists every field.
3. **Check, fix, repeat.** `vastu check --strict-rules` returns one JSON report: each problem has a code, the exact line and a fix hint, often a ready-made JSON Patch. The agent loops until it is clean and renders `vastu preview` images to look at its work.
4. **Deliver.** `vastu drawings`, `vastu export --format ifc`, `vastu boq` and `vastu worker` produce the package for engineers and the site.

## One text file in, a construction package out

A building is a `build.toml` file: levels, wall types, walls, doors, fixtures, sheets. It reads like a schedule and diffs like code. A file starts with its format number and, optionally, the project and its revisions, which the title blocks, schedules and IFC header then carry:

```toml
format = 1

[project]
name     = "Dar Al Yasmin"
revision = "B"
status   = "for-review"      # preliminary | for-review | for-permit
date     = "2026-12-20"

[[revision]]
id   = "B"
date = "2026-12-20"
note = "Structure added"
```

Excerpt from [`examples/villa/build.toml`](examples/villa/build.toml):

```toml
[[wall]]
id    = "ext_g"
type  = "external"
level = "ground"
path  = [[3.15, 6.15], [22.85, 6.15], [22.85, 19.85], [3.15, 19.85]]
closed = true

[[door]]
id     = "main_entrance"
wall   = "ext_g_1"
offset = 8.8
width  = 1.8
height = 2.8
operation = "double"

[[fixture]]
id       = "wc_parents"
room     = "parents_bath"
kind     = "wc"
position = [14.595, 7.45]

[[sheet]]
id    = "A-101"
title = "Ground floor plan"
paper = "A1"
scale = 50
view  = { kind = "plan", level = "ground", cut_height = 1.2 }
```

What comes out:

- **Drawings.** `vastu drawings` writes a 46-sheet set for the villa as one PDF, plus an SVG and a DXF per sheet. Architectural: site plan, floor plans, roof plan, annex plans, sections, elevations, room, door and window schedules. Structural: foundation plan, framing plans per floor, column, beam and footing schedules, and typical details. Services: water supply, drainage with chamber levels, risers, power and lighting, single-line diagram and board schedules, fire alarm and HVAC layouts. DXF opens in FreeCAD and AutoCAD.
- **Structure.** A `[structural]` table turns on a preliminary designer: a column grid placed inside walls, spans kept to 6 m or less, beams, slabs, ground beams, and pad footings sized from soil bearing. For the villa: 100 columns, 239 beams and 53 footings, with the design report in `structure.json`. Preliminary only; a structural engineer must design and stamp.
- **Services.** Every `[[system]]` with `route = "auto"` is routed and sized: cold and hot water, drainage with falls, vents, rainwater, condensate, refrigerant, supply and return air, power sub-mains, final circuits, data and fire alarm. Routes keep to the ceiling voids and shafts, reserve space for each run's real size and are checked for clashes with the structure and each other (sleeves recorded where they pass through beams and slabs). The villa has 13 networks and 65 circuits, with voltage drop, RCD grouping, pipe and duct sizing, room cooling loads, detector coverage and drainage chamber checks, and 0 clash errors. Preliminary; requires MEP engineer design and stamp.
- **BIM.** `vastu export --format ifc` writes IFC4 with storeys, grid, layered walls, openings, doors, windows, slabs, roof, stairs, spaces, columns, beams and footings with concrete grades. IfcOpenShell validation reports 0 issues.
- **Quantities.** `vastu boq` writes CSV and XLSX: 209 items for the villa, with a floor-area summary first. Includes excavation, blinding, concrete by grade (334 m3), reinforcement by bar size (28.5 t), formwork and below-ground waterproofing. Estimates only; not for tender without review by a quantity surveyor.
- **Site documents.** `vastu worker` writes what a site team uses, as PDF, CSV and XLSX: a bar bending schedule (1,791 bar marks, shape codes in the style of BS 8666), 8 pour cards with concrete volumes, checklists and hold points, and setting-out coordinates for the grid, columns, footings and levels.
- **Rule checks.** `vastu check` runs 28 design asserts and two rule packs (25 generic checks and 54 in the `uae-ad-villa` pack, covering plot, setbacks, rooms, stairs, accessory buildings and structure). The villa passes 1,168 rule evaluations with 0 failures, strict mode included. All rule values are unverified and advisory.
- **3D model.** `vastu view` opens a walkable model in the browser (WebGPU). `vastu preview --only column/,beam/,footing/` renders the structure alone.

<p align="center"><img src="site/assets/villa-plan-ground.jpg" alt="Ground floor plan sheet of the villa" width="100%"></p>
<p align="center"><img src="site/assets/villa-cutaway.jpg" alt="Cutaway 3D view of the villa" width="100%"></p>

Real rows from the villa bill of quantities:

| Ref | Section | Item | Unit | Qty |
|---|---|---|---|---:|
| S01.003 | Summary | GFA level ground, sum of room gross areas | m2 | 269.890 |
| S02.002 | Slabs | Slab 200 mm concrete at level first, net of holes | m2 | 260.788 |
| S03.013 | Walls | Wall external at level ground, 200 mm block (structure), net area | m2 | 228.080 |
| S04.001 | Doors | Door 1000x2200 mm, single, aluminium frame and leaf | nr | 1.000 |
| S06.001 | Floor finishes | Floor finish marble_floor, gross room area | m2 | 296.380 |
| S09.001 | Roof | Roof flat, 55 mm membrane, surface area | m2 | 269.890 |
| S16.001 | Structural concrete | Concrete C40, footings | m3 | 54.553 |
| S17.004 | Reinforcement | Reinforcement, 16 mm bars, fy 460 MPa | kg | 11528.167 |
| S18.003 | Formwork | Formwork to columns | m2 | 666.355 |

### Structure, services and site documents

| | |
|---|---|
| <img src="site/assets/villa-structure.jpg" alt="Preliminary structural frame: footings, columns, beams and slabs" width="100%"> | <img src="site/assets/villa-services.jpg" alt="All 13 service networks coordinated with no clashes" width="100%"> |
| **Structure** (preliminary): 100 columns, 239 beams, 53 footings | **All services** together: 0 clashes, sleeves through beams |
| <img src="site/assets/villa-plumbing.jpg" alt="Plumbing and drainage only" width="100%"> | <img src="site/assets/villa-electrical.jpg" alt="Electrical, data and fire alarm only" width="100%"> |
| **Plumbing and drainage**: water from roof tanks, drains to 15 chambers | **Electrical**: 65 circuits, sub-mains, data, fire alarm loop |
| <img src="site/assets/villa-hvac.jpg" alt="Air conditioning ducts, units and refrigerant only" width="100%"> | <img src="site/assets/villa-sleeves.jpg" alt="Sleeve schedule tied to the pours" width="100%"> |
| **Air conditioning**: 16 ducted split units, ducts sized by velocity | **Sleeve schedule**: every crossing, tied to its pour |


<p align="center"><img src="site/assets/villa-structure.jpg" alt="Preliminary structural frame of the villa: footings, columns, beams and slabs" width="100%"></p>
<p align="center"><img src="site/assets/villa-sheet-foundation.jpg" alt="Foundation plan sheet S-100 with grid, footings and ground beams" width="100%"></p>
<p align="center"><img src="site/assets/villa-bbs.jpg" alt="First page of the villa bar bending schedule" width="100%"></p>

## Why it is different

- **Reviewable text.** A change to the building is a git diff an engineer can read.
- **Deterministic.** The same input always gives the same output.
- **Rules that cite sources.** Each rule names its source and says whether it is verified. Today none are.
- **Open formats.** PDF, DXF, IFC, CSV and XLSX.
- **One offline binary.** One Rust binary, no C or C++ linked; works without a network.
- **Errors an agent can fix.** Every error has a code, the exact location and, where possible, a JSON Patch fix ([ERRORS](docs/ERRORS.md)).

## The villa

The reference project in [`examples/villa`](examples/villa) is a UAE villa on a 30 by 25 m plot: a 20 by 14 m main house (ground, first floor and roof), a detached men's majlis, a service block, a three-car carport and a roof plant screen. It has 40 rooms, a preliminary concrete frame (100 columns, 239 beams, 53 footings), 13 routed service networks with 65 electrical circuits, and a 46-sheet drawing set; it passes 1,168 rule checks with 0 failures and 0 service clashes.

| | |
|---|---|
| <img src="site/assets/villa-corner.jpg" alt="Street corner view" width="100%"> | <img src="site/assets/villa-garden.jpg" alt="Rear garden" width="100%"> |
| <img src="site/assets/villa-roof.jpg" alt="Roof terrace and plant screen" width="100%"> | <img src="site/assets/villa-majlis.jpg" alt="Inside the majlis" width="100%"> |

### The drawing set (46 sheets; a selection)

| | |
|---|---|
| <img src="site/assets/villa-plan-ground.jpg" alt="Ground floor plan" width="100%"> | <img src="site/assets/villa-sheet-elevation.jpg" alt="Elevation" width="100%"> |
| A-101 Ground floor plan | A-301 Elevation |
| <img src="site/assets/villa-sheet-water.jpg" alt="Water supply plan" width="100%"> | <img src="site/assets/villa-sheet-drainage.jpg" alt="Drainage plan with chamber levels" width="100%"> |
| P-101 Water supply | P-201 Drainage with chamber levels |
| <img src="site/assets/villa-sheet-power.jpg" alt="Power and lighting plan" width="100%"> | <img src="site/assets/villa-sheet-singleline.jpg" alt="Single-line diagram" width="100%"> |
| E-101 Power and lighting | E-601 Single-line diagram |
| <img src="site/assets/villa-sheet-firealarm.jpg" alt="Fire alarm layout" width="100%"> | <img src="site/assets/villa-sheet-hvac.jpg" alt="HVAC layout" width="100%"> |
| FA-101 Fire alarm | M-101 HVAC |

The plan from bare plot to completion is in [docs/VILLA-SPEC.md](docs/VILLA-SPEC.md): 13 construction stages, the full sheet list, requirements by discipline with citations, and the design of a cost and manpower module.

## UAE first

[docs/uae-requirements](docs/uae-requirements) holds 757 requirements extracted from 24 public UAE documents (Abu Dhabi DMT and ADM, DoE, Estidama, Ras Al Khaimah, Dubai Municipality, DDA and Trakhees, Aldar, Sharjah), each with page and clause. We start in the UAE because permit authorities there are moving toward BIM submissions and automated checks. This is our reading of public documents; no authority has endorsed or reviewed Vastu.

## Roadmap

1. **Building**: done (villa).
2. **Structure**: done, preliminary (grid, footings, columns, beams, slabs, reinforcement).
3. **Services**: done, preliminary (plumbing and drainage, electrical, fire alarm, HVAC, clash checks).
4. **Worker outputs and 4D build sequence**: bar bending schedule, pour cards, setting-out, sleeve schedule and first-fix checklists done. Next: a 4D programme generated from the model (tasks, dependencies, durations from quantities and crew rates, Gantt) and a construction video rendered from it, plus task cards for crews.
5. **Agent connectors**: first, skill packages that need no MCP (a Claude Code skill and plugin with `/vastu` commands, Codex `AGENTS.md`, Gemini CLI `GEMINI.md`, Cursor, Windsurf and Copilot rules), so coding agents run the `vastu` CLI directly. Then an optional local MCP connector (`vastu mcp`, stdio, runs on your machine, no hosting) for chat apps such as Claude Desktop and ChatGPT desktop. Both stay outside the core.
6. **Cost and manpower.**
7. **Engineer-reviewed permit set for one real villa.**
8. **Compounds.**
9. **Communities.**
10. **Cities.**

Detail: [ROADMAP](docs/ROADMAP.md), [BUILDINGS](docs/BUILDINGS.md). Live status: [project board](https://github.com/users/elephantclock/projects/1).

## Try it

```bash
git clone https://github.com/elephantclock/vastu && cd vastu
cargo install --path crates/vastu-cli     # stable Rust; no other tools needed

# Quick start: a small, complete two-storey house you can read in one sitting
vastu new villa-starter --dir my-villa
cd my-villa
vastu check --strict-rules
vastu preview --all                       # PNGs in .vastu/preview/
vastu drawings
cd ..

# The full example
cd examples/villa
vastu check
vastu drawings
vastu export --format ifc
vastu boq
vastu worker
vastu view
```

`villa-starter` is 11 rooms with a stair, structure, fixtures and services, and every table in its `build.toml` is commented. Agents authoring a building should follow [`agents/mestri/BUILDINGS-GUIDE.md`](agents/mestri/BUILDINGS-GUIDE.md). Vastu is not packaged or released yet; build it from source.

## Status and limits

The building, its preliminary structure and services work: the villa, its drawings, IFC, quantities, site documents and rule checks. Not built yet:

- The 4D build sequence and task cards in crew languages.
- Structural analysis. Today's sizing is rule-of-thumb from spans and soil bearing, not a frame analysis; steel comes out at about 85 kg per m3 of concrete, below the 100 to 150 typical for villas.
- The cost and manpower module (designed, not built).
- Review by a licensed engineer. None has happened yet.
- Interiors are basic.

> **Vastu output is not for construction.** Drawings, models and quantities need review and stamping by a licensed engineer. Rule packs are advisory and unverified; no code compliance is claimed.

## Build with us, using your AI agent

Vastu is planned as **issues small enough for one AI agent session**. Use whatever agent you have, including free tiers. Mestri, the master mason, is the builder agent: the guide any AI coding agent follows to build with Vastu.

1. Pick an issue labelled [`agent-ready`](https://github.com/elephantclock/vastu/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) and comment `/claim` (or just say you're on it).
2. Point your agent at [`AGENTS.md`](AGENTS.md). It contains the rules, commands and definition of done.
3. Open a PR with tests (and preview images if it renders anything). A human reviews every merge.

Details: **[CONTRIBUTING.md](CONTRIBUTING.md)**. Questions and ideas: **[Discussions](https://github.com/elephantclock/vastu/discussions)**.

## License

Vastu is **source-available** under the [PolyForm Noncommercial License 1.0.0](LICENSE): free for personal, study, research and non-profit use. **Commercial use needs a commercial licence** from ElephantClock Technology; see [COMMERCIAL.md](COMMERCIAL.md) or write to info@elephantclock.ae. Contributions are accepted under the [Contributor License Agreement](CLA.md). Versions published before 21 December 2026 were released under MIT or Apache-2.0 and keep those terms. Third-party code keeps its own licence (see `crates/vastu-core/src/blake3.rs` and `crates/vastu-draw/HERSHEY-LICENSE`).

---

<p align="center">
Stewarded by <a href="https://elephantclock.ae"><b>ElephantClock</b></a>, Abu Dhabi. Named after Al-Jazari's 12th-century Elephant Clock, which brought together knowledge from Greek, Indian, Persian, African, Egyptian and Chinese makers. Vastu is built the same way: together. Contact: info@elephantclock.ae
</p>
