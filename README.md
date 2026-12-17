<p align="center">
  <img src="site/assets/vastu-banner.svg" alt="Vastu: describe a place, walk through it in seconds" width="100%">
</p>

<p align="center">
  <a href="https://elephantclock.github.io/vastu/"><b>Website</b></a> ·
  <a href="docs/DESIGN.md"><b>Design</b></a> ·
  <a href="docs/ROADMAP.md"><b>Roadmap</b></a> ·
  <a href="https://github.com/users/elephantclock/projects/1"><b>Project board</b></a> ·
  <a href="CONTRIBUTING.md"><b>Build with us</b></a> ·
  <a href="https://github.com/elephantclock/vastu/discussions"><b>Discussions</b></a>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-design%20%2B%20M0-C29B40">
  <img alt="language" src="https://img.shields.io/badge/100%25-Rust-2D3628">
  <img alt="license" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-913D3D">
  <img alt="agents welcome" src="https://img.shields.io/badge/AI%20agents-welcome-C06E3F">
</p>

# Vastu

**Vastu is an open-source, pure-Rust world compiler built for AI agents.**
An agent (or a person) describes a place in a plain text file. Vastu turns it into a **verified, beautiful, walkable 3D world**: buildings exact to the centimetre, terrain, rivers, gardens and light. It **proves** the result is right, and **shares** it as one file anyone can open in a browser.

> *Vastu* (वास्तु): Sanskrit for "site, dwelling"; *Vastu Shastra* is the classical science of architecture.
> **Mestri** (*mestri / mistri*): the master mason. In this project it is the **builder agent**: the guide any AI coding agent follows to build worlds with Vastu.

```bash
vastu new taj --template mughal_garden   # a world description, ready to edit
vastu watch                              # build + live preview; edits appear in under a second
vastu check                              # JSON report: dimensions, budgets, reference images
vastu share --out taj.html               # one offline file: walk through it on any phone
vastu export --format glb                # to Unreal, Godot, Blender, the web
```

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

**Design complete; starting milestone M0** (workspace, CI, schema). Nothing here is production-ready yet, which makes it a good time to shape it.

| Milestone | What | Status |
|---|---|---|
| M0 | Workspace, CI, pure-Rust gate, `schema`/`validate`/`doctor` | 🟡 in progress |
| M1 | Geometry + robust booleans + build graph + glTF | ⚪ planned |
| M2 | Terrain, rivers, vegetation | ⚪ planned |
| M3 | Renderer, preview, image regression | ⚪ planned |
| M4 | Web viewer, live reload, share | ⚪ planned |
| M5 | Look presets, templates, replay, **Mestri** | ⚪ planned |
| M6 | Hardening + the Taj Mahal acceptance world | ⚪ planned |

Live status: **[project board](https://github.com/users/elephantclock/projects/1)** · plan: **[ROADMAP](docs/ROADMAP.md)**.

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

## Prototype renders

These come from the Blender/Unreal R&D prototype that shaped Vastu's design, not from Vastu itself (yet):

<p align="center"><img src="site/assets/taj-prototype.jpg" alt="Prototype Taj Mahal render (Unreal Engine 5.9, R&D)" width="85%"></p>

## License

Dual-licensed under **MIT** or **Apache-2.0**, at your option. Contributions are accepted under the same terms.

---

<p align="center">
Stewarded by <a href="https://elephantclock.ae"><b>ElephantClock</b></a>, Abu Dhabi. Named after Al-Jazari's 12th-century Elephant Clock, which brought together knowledge from Greek, Indian, Persian, African, Egyptian and Chinese makers. Vastu is built the same way: together.
</p>
