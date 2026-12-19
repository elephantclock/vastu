<p align="center">
  <img src="site/assets/vastu-banner.svg" alt="Vastu: describe a building, get drawings, BIM and quantities" width="100%">
</p>

<p align="center">
  <a href="https://elephantclock.github.io/vastu/"><b>Website</b></a> ·
  <a href="https://elephantclock.github.io/vastu/demo/taj.html"><b>Taj demo</b></a> ·
  <a href="docs/DESIGN.md"><b>Design</b></a> ·
  <a href="docs/ROADMAP.md"><b>Roadmap</b></a> ·
  <a href="https://github.com/users/elephantclock/projects/1"><b>Project board</b></a> ·
  <a href="CONTRIBUTING.md"><b>Build with us</b></a> ·
  <a href="https://github.com/elephantclock/vastu/discussions"><b>Discussions</b></a>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-early-C29B40">
  <img alt="language" src="https://img.shields.io/badge/100%25-Rust-2D3628">
  <img alt="license" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-913D3D">
  <img alt="agents welcome" src="https://img.shields.io/badge/AI%20agents-welcome-C06E3F">
</p>

# Vastu

**Describe a building. Get drawings, BIM and quantities.**

Vastu is an open engineering compiler for construction. An AI agent describes a building as text; Vastu compiles it into a checked 3D model, a drawing set, an IFC (BIM) model, a bill of quantities and rule-check results that engineers can review and stamp, and, next, site instructions crews can build from. We start with one building (a UAE villa), then compounds, communities and cities. **Mestri** is the builder agent. Stewarded by [ElephantClock](https://elephantclock.ae), Abu Dhabi.

> **Vastu output is not for construction.** Drawings, models and quantities need review and stamping by a licensed engineer. Rule packs are advisory and unverified; no code compliance is claimed.

<p align="center"><img src="site/assets/villa-front.jpg" alt="Front view of the example villa, rendered by Vastu" width="100%"></p>

## One text file in, a construction package out

A building is a `world.toml` file: levels, wall types, walls, doors, fixtures, sheets. It reads like a schedule and diffs like code. Excerpt from [`examples/villa/world.toml`](examples/villa/world.toml):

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

- **Drawings.** `vastu drawings` writes a 17-sheet set for the villa (site plan, floor plans, roof plan, annex plans, sections, elevations, room, door and window schedules) as one PDF, plus an SVG and a DXF per sheet. DXF opens in FreeCAD.
- **BIM.** `vastu export --format ifc` writes IFC4 with storeys, layered walls, openings, doors, windows, slabs, roof, stairs and spaces. IfcOpenShell validation reports 0 issues.
- **Quantities.** `vastu boq` writes CSV and XLSX: 183 items for the villa, with a floor-area summary first. Estimates only; not for tender without review by a quantity surveyor.
- **Rule checks.** `vastu check` runs 28 design asserts and rule packs. The villa passes 393 rules with 0 failures (20 generic checks and 30 in the `uae-ad-villa` pack). All rule values are unverified and advisory.
- **3D model.** `vastu view` opens a walkable model in the browser (WebGPU).

<p align="center"><img src="site/assets/villa-plan-ground.jpg" alt="Ground floor plan sheet of the villa" width="100%"></p>
<p align="center"><img src="site/assets/villa-cutaway.jpg" alt="Cutaway 3D view of the villa" width="100%"></p>

Real rows from the villa bill of quantities:

| Ref | Section | Item | Unit | Qty |
|---|---|---|---|---:|
| S01.003 | Summary | GFA level ground, sum of room gross areas | m2 | 269.890 |
| S02.003 | Slabs | Slab 250 mm limestone at level ground, net of holes | m2 | 283.410 |
| S03.013 | Walls | Wall external at level ground, 200 mm block (structure), net area | m2 | 227.880 |
| S04.001 | Doors | Door 1000x2200 mm, single, aluminium frame and leaf | nr | 1.000 |
| S06.001 | Floor finishes | Floor finish marble_floor, gross room area | m2 | 296.380 |
| S09.001 | Roof | Roof flat, 55 mm membrane, surface area | m2 | 269.890 |

## Why it is different

- **Reviewable text.** A change to the building is a git diff an engineer can read.
- **Deterministic.** The same input always gives the same output.
- **Rules that cite sources.** Each rule names its source and says whether it is verified. Today none are.
- **Open formats.** PDF, DXF, IFC, CSV and XLSX.
- **One offline binary.** One Rust binary, no C or C++ linked; works without a network.
- **Errors an agent can fix.** Every error has a code, the exact location and, where possible, a JSON Patch fix ([ERRORS](docs/ERRORS.md)).

## The villa

The reference project in [`examples/villa`](examples/villa) is a UAE villa on a 30 by 25 m plot: a 20 by 14 m main house (ground, first floor and roof), a detached men's majlis, a service block, a three-car carport and a roof plant screen. It has 40 rooms, 53 fixtures, 283 electrical devices, 55 equipment items and 57 circuits, and compiles to 286,282 triangles.

| | |
|---|---|
| <img src="site/assets/villa-roof.jpg" alt="View of the villa roof and plant screen" width="100%"> | <img src="site/assets/villa-interior.jpg" alt="Interior view of a villa room (interiors are basic for now)" width="100%"> |
| <img src="site/assets/villa-plan-first.jpg" alt="First floor plan sheet of the villa" width="100%"> | <img src="site/assets/villa-cutaway.jpg" alt="Cutaway 3D view of the villa" width="100%"> |

The plan from bare plot to completion is in [docs/VILLA-SPEC.md](docs/VILLA-SPEC.md): 13 construction stages, the full sheet list, requirements by discipline with citations, and the design of a cost and manpower module.

## UAE first

[docs/uae-requirements](docs/uae-requirements) holds 757 requirements extracted from 24 public UAE documents (Abu Dhabi DMT and ADM, DoE, Estidama, Ras Al Khaimah, Dubai Municipality, DDA and Trakhees, Aldar, Sharjah), each with page and clause. We start in the UAE because permit authorities there are moving toward BIM submissions and automated checks. This is our reading of public documents; no authority has endorsed or reviewed Vastu.

## Roadmap

1. **Building**: done (villa).
2. **Structure**: grid, footings, beams, reinforcement. Next.
3. **Services**: plumbing and drainage, electrical, fire alarm, HVAC routing.
4. **Worker outputs and 4D build sequence.**
5. **Cost and manpower.**
6. **Engineer-reviewed permit set for one real villa.**
7. **Compounds.**
8. **Communities.**
9. **Cities.**

Detail: [ROADMAP](docs/ROADMAP.md), [BUILDINGS](docs/BUILDINGS.md). Live status: [project board](https://github.com/users/elephantclock/projects/1).

## Try it

```bash
git clone https://github.com/elephantclock/vastu && cd vastu
cargo install --path crates/vastu-cli     # stable Rust; no other tools needed
cd examples/villa
vastu check
vastu drawings
vastu export --format ifc
vastu boq
vastu view
```

Vastu is not packaged or released yet; build it from source.

## Status and limits

The building works: the villa, its drawings, IFC, quantities and rule checks. Not built yet:

- Structural design (grid, footings, beams, reinforcement). This is next.
- Routed pipes, cables and ducts.
- Worker outputs: setting-out, bar bending schedules, task cards in crew languages.
- The cost and manpower module (designed, not built).
- Review by a licensed engineer. None has happened yet.
- Interiors are basic.

> **Vastu output is not for construction.** Drawings, models and quantities need review and stamping by a licensed engineer. Rule packs are advisory and unverified; no code compliance is claimed.

## Also builds heritage and landscapes

Vastu began as a world compiler and that part still works: terrain, rivers, trees, domes and arches, and five starter templates (`vastu new --list`). The Taj Mahal example passes 17 measured checks.

<p align="center"><img src="site/assets/vastu-taj-front.jpg" alt="The Taj Mahal example at golden hour, rendered by Vastu" width="100%"></p>
<p align="center"><img src="site/assets/vastu-gallery.jpg" alt="The five starter worlds and a city gate built by an AI agent following the Mestri guide" width="100%"></p>

**[Walk through the Taj example in your browser](https://elephantclock.github.io/vastu/demo/taj.html)** (13 MB, works offline once loaded). `vastu replay` makes a build timelapse.

## Build with us, using your AI agent

Vastu is planned as **issues small enough for one AI agent session**. Use whatever agent you have, including free tiers. Mestri, the master mason, is the builder agent: the guide any AI coding agent follows to build with Vastu.

1. Pick an issue labelled [`agent-ready`](https://github.com/elephantclock/vastu/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) and comment `/claim` (or just say you're on it).
2. Point your agent at [`AGENTS.md`](AGENTS.md). It contains the rules, commands and definition of done.
3. Open a PR with tests (and preview images if it renders anything). A human reviews every merge.

Details: **[CONTRIBUTING.md](CONTRIBUTING.md)**. Questions and ideas: **[Discussions](https://github.com/elephantclock/vastu/discussions)**.

## License

Dual-licensed under **MIT** or **Apache-2.0**, at your option. Contributions are accepted under the same terms.

---

<p align="center">
Stewarded by <a href="https://elephantclock.ae"><b>ElephantClock</b></a>, Abu Dhabi. Named after Al-Jazari's 12th-century Elephant Clock, which brought together knowledge from Greek, Indian, Persian, African, Egyptian and Chinese makers. Vastu is built the same way: together. Contact: info@elephantclock.ae
</p>
