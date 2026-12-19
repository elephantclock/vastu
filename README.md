<p align="center">
  <img src="site/assets/vastu-banner.svg" alt="Vastu: describe a place, walk through it in seconds" width="100%">
</p>

<p align="center">
  <a href="https://elephantclock.github.io/vastu/"><b>Website</b></a> ·
  <a href="https://elephantclock.github.io/vastu/demo/taj.html"><b>Live demo</b></a> ·
  <a href="docs/DESIGN.md"><b>Design</b></a> ·
  <a href="docs/ROADMAP.md"><b>Roadmap</b></a> ·
  <a href="https://github.com/users/elephantclock/projects/1"><b>Project board</b></a> ·
  <a href="CONTRIBUTING.md"><b>Build with us</b></a> ·
  <a href="https://github.com/elephantclock/vastu/discussions"><b>Discussions</b></a>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-M0%E2%80%93M5%20built-C29B40">
  <img alt="language" src="https://img.shields.io/badge/100%25-Rust-2D3628">
  <img alt="license" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-913D3D">
  <img alt="agents welcome" src="https://img.shields.io/badge/AI%20agents-welcome-C06E3F">
</p>

# Vastu

**Vastu is an open-source, pure-Rust world compiler built for AI agents.**
An agent (or a person) describes a place in a plain text file. Vastu turns it into a **verified, beautiful, walkable 3D world**: buildings exact to the centimetre, terrain, rivers, gardens and light. It **proves** the result is right, and **shares** it as one file anyone can open in a browser.

> *Vastu* (वास्तु): Sanskrit for "site, dwelling"; *Vastu Shastra* is the classical science of architecture.
> **Mestri** (*mestri / mistri*): the master mason. In this project it is the **builder agent**: the guide any AI coding agent follows to build worlds with Vastu.

<p align="center"><img src="site/assets/vastu-taj-front.jpg" alt="The Taj Mahal example at golden hour, rendered by Vastu" width="100%"></p>

```bash
vastu new river-village          # a starter world, ready to edit
vastu build                      # compile it: cached and deterministic
vastu check                      # JSON report: measured dimensions, budgets, watertight parts
vastu view --open                # walk through it in the browser; `vastu watch` rebuilds as you edit
vastu share --out village.html   # one offline file anyone can open
vastu replay --out build.html    # a timelapse of the world being built
vastu export --format glb        # to Blender, Godot or Unreal
```

**[Walk through the Taj example in your browser](https://elephantclock.github.io/vastu/demo/taj.html)** (13 MB, works offline once loaded).

## Why

Today's engines were built for people clicking in editors. Agents driving them hit **silent failures, opaque errors, async-only tools and no way to prove a result is correct**. We hit every one of those building a Taj Mahal prototype in Blender and Unreal ([design §B](docs/DESIGN.md#appendix-b-lessons-carried-over-from-the-blenderunreal-prototypes)).

Vastu is the opposite by design:

| Agents need | Vastu gives |
|---|---|
| Text they can read and diff | One `world.toml` with a JSON Schema |
| Fast, reliable feedback | Deterministic, cached builds; JSON from every command |
| Errors they can act on | Error codes + exact location + a JSON Patch fix |
| Proof, not "trust me" | Dimension checks, budgets, image regression against approved frames |
| Results people love | Beautiful-by-default lighting, live preview, one-file sharing, build timelapse |

## Status

**Milestones M0 to M5 are built and on `main`.** Everything below works today, built from source. It is not packaged or released yet; M6 (hardening) is next.

| Milestone | What | Status |
|---|---|---|
| M0 | Workspace, pure-Rust gate, `schema` / `validate` / `doctor` / `explain` | ✅ built |
| M1 | Geometry, architecture kinds, robust booleans, cached build graph, glTF export | ✅ built |
| M2 | Terrain, rivers, procedural trees and scatter | ✅ built |
| M3 | Renderer, `preview` (GPU or pure-Rust CPU fallback), measured `check` | ✅ built |
| M4 | Browser viewer (WebGPU / WebGL2), `watch`, one-file `share` | ✅ built |
| M5 | Look presets, 5 templates (`vastu new`), `replay`, the **Mestri** guide, field-tested | ✅ built |
| M6 | Cross-platform CI, phones, Unreal adapter, first release | ⏭ next |

The [Taj example](examples/taj/world.toml) passes 17 measured checks and renders 2.5 million triangles in about 70 ms on an Apple M2 Max. The [Mestri field test](examples/mestri/FINDINGS.md) had an AI agent build three new worlds from one-line requests using only the guide; its findings shaped the latest fixes.

**Buildings track (phases A and B built).** Realistic homes with architectural drawings, quantities and IFC / DXF / PDF export, checked against rule packs. The G+1 villa in [`examples/villa`](examples/villa) is the test project. Run these from `examples/villa`:

- `vastu drawings` writes the 12-sheet PDF set, plus an SVG and a DXF per sheet, to `.vastu/drawings`.
- `vastu export --format ifc --out villa.ifc` writes an IFC4 model for BIM viewers.
- `vastu boq --format csv,xlsx` writes the bill of quantities. These are estimates only.
- `vastu check` runs the generic rule pack. Add `--strict-rules` to make rule failures fail the check.

Drawings and quantities need review and stamping by a licensed engineer before any permit or construction use. Plumbing, electrical and HVAC are next. See [BUILDINGS.md](docs/BUILDINGS.md).

Live status: **[project board](https://github.com/users/elephantclock/projects/1)** · plan: **[ROADMAP](docs/ROADMAP.md)** · error codes: **[ERRORS](docs/ERRORS.md)**.

### Try it

```bash
git clone https://github.com/elephantclock/vastu && cd vastu
cargo install --path crates/vastu-cli     # stable Rust; no other tools needed
vastu new --list                          # courtyard-house, hill-fort, pavilion-garden, river-village, minaret
```

## Principles

1. **Pure Rust, everywhere.** No third-party C/C++ is linked; missing pieces are reimplemented in Rust from public specs.
2. **Text in, verified world out.** Every feature ships with an automatic check.
3. **Deterministic and local.** Same input gives the same output. Works offline, with no telemetry.
4. **Exact where it matters.** Structures are specified, never guessed. AI is optional and never touches structural geometry or inscriptions.
5. **Export first.** Useful with Unreal, Godot and Blender from day one; our own runtime grows behind it.

## Build with us, using your AI agent

Vastu is planned as **issues small enough for one AI agent session**. Use whatever agent you have, including free tiers:

1. Pick an issue labelled [`agent-ready`](https://github.com/elephantclock/vastu/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) and comment `/claim` (or just say you're on it).
2. Point your agent at [`AGENTS.md`](AGENTS.md). It contains the rules, commands and definition of done.
3. Open a PR with tests (and preview images if it renders anything). A human reviews every merge.

Details: **[CONTRIBUTING.md](CONTRIBUTING.md)**. Questions and ideas: **[Discussions](https://github.com/elephantclock/vastu/discussions)**.

## Made with Vastu

Every image comes from a `world.toml` in this repository, built and rendered by Vastu.

<p align="center"><img src="site/assets/vastu-taj-aerial.jpg" alt="Aerial view of the Taj example: river, walled four-part garden and the mausoleum on its plinth" width="100%"></p>

<p align="center"><img src="site/assets/vastu-gallery.jpg" alt="The five starter worlds and a city gate built by an AI agent following the Mestri guide" width="100%"></p>
<p align="center"><sub>The five starter worlds (<code>vastu new</code>) and a city gate an AI agent built from a one-line request by following the Mestri guide.</sub></p>

## License

Dual-licensed under **MIT** or **Apache-2.0**, at your option. Contributions are accepted under the same terms.

---

<p align="center">
Stewarded by <a href="https://elephantclock.ae"><b>ElephantClock</b></a>, Abu Dhabi. Named after Al-Jazari's 12th-century Elephant Clock, which brought together knowledge from Greek, Indian, Persian, African, Egyptian and Chinese makers. Vastu is built the same way: together.
</p>
