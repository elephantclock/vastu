# Vastu roadmap

Live tracking: the **GitHub Project board** (status per task), **milestones** (M0–M6) and **labels** (`ws:*`, `agent-ready`, …).
This file is the plan; the board is the truth for status.

## Minimum Lovable Product

**Status (December 2026): M0–M5 are built and on `main`; M6 is next.** Notable additions beyond the plan: a pure-Rust CPU fallback for `preview`, measurable openings, and a Mestri field test (`examples/mestri/`).

| Milestone | Goal | Exit criteria |
|---|---|---|
| **M0 Skeleton** | Workspace, CI, pure-Rust gate, report types, error codes, `schema`/`validate`/`doctor` | CI green on macOS/Linux/Windows; `vastu doctor --json` works |
| **M1 Geometry + build** | Primitives, lathe/prism/sweep, arches + openings, robust booleans, build graph + cache, glTF export | Taj structures match bounds within ±1 cm; booleans watertight; no silent failures |
| **M2 Terrain, water, vegetation** | Heightfields, pads, rivers, auto-materials, procedural trees + impostors, scatter | Budgets met; trees keep leaves at all LODs |
| **M3 Renderer + preview** | wgpu PBR, shadows, sky, fog, water, foliage, headless capture, image regression | Reference frames approved for the Taj |
| **M4 Viewer, live reload, share** | WASM viewer (WebGPU + WebGL2), measure tool, `watch` under 1 s, `share` HTML ≤ 60 MB | Runs on desktop + one iOS + one Android phone |
| **M5 Lovable polish** | Look presets, 3 templates, `replay` (rav1e), `explain`, **Mestri** guide + subagent | Mestri builds each template from a one-line request to green |
| **M6 Hardening** | Known-bad fixtures, cross-OS determinism, perf budgets, Unreal adapter, launch demo | MLP acceptance (DESIGN §15) passes |

## Track: buildings with engineering plans (in progress)
Realistic homes and buildings with coordinated engineering deliverables: architectural drawings, plumbing and drainage, electrical, HVAC, schedules, quantities, PDF / DXF / IFC export, checked against rule packs (generic first, then UAE). First acceptance project: a G+1 villa. Design: [BUILDINGS.md](BUILDINGS.md). Permit and construction drawings still need review and stamping by a licensed engineer.

| Phase | Scope | Status |
|---|---|---|
| A | Building model, layered walls, rooms, slabs, roofs, doors and windows with glass, stairs | Built |
| B | Drawings (plans, sections, elevations, schedules) as PDF, SVG and DXF; IFC; bill of quantities | Built |
| C | Plumbing and drainage: routing, sizing, falls, checks | Built (preliminary) |
| D | Electrical and fire alarm: circuits, loads, cable sizing, layouts, single-line diagrams | Built (preliminary) |
| E | HVAC, coordinated routing and clash detection, sleeves | Built (preliminary) |
| F | Structure: grid, footings, beams, slabs, reinforcement, worker documents | Built (preliminary) |
| G | **4D build sequence:** tasks generated from the model with dependencies (no slab before its columns, no walls before the slab), durations from BOQ quantities and crew rates, a dated programme (Gantt), and `vastu replay` rendering the construction video from that programme with date and progress on each frame; task cards for crews | Next |
| H | **Agent connectors:** skill packages without MCP (Claude Code skill and plugin with `/vastu` commands, Codex `AGENTS.md`, Gemini CLI `GEMINI.md`, Cursor, Windsurf and Copilot rules) so coding agents run the CLI directly; then an optional local MCP connector (`vastu mcp`, stdio, on the user's machine, no hosting) for chat apps. Both live outside the core, which stays AI-free and deterministic. | Planned |
| I | Cost and manpower from the quantities and the programme | Planned |

The UAE rule pack comes later. Its values stay unverified until someone checks each one against its source.

## After the MLP
1. **Architecture+:** pure-Rust exact CAD (B-rep), fillets, STEP, facade grammars, dimensioned drawings.
2. **Cities and worlds:** roads, parcels, building generators, streaming, navigation.
3. **Quality tiers everywhere:** device probe, automatic tiers, pure-Rust ETC2/ASTC encoders.
4. **Optional AI plugins:** materials, upscaling, paired visual QA (never structural).
5. **Live runtime:** walk/fly, physics, JSON-RPC control surface, record/replay.
6. **Game layer:** sandboxed WASM gameplay scripts, characters, save/load, packaged builds.
7. **Multiplayer + platform:** visit-together links → authoritative servers → publishing (private beta).
8. **High-end rendering:** virtual geometry, ray-traced GI, cinematic output.

## Research tracks (pure-Rust gaps)
ETC2/ASTC texture encoders · Zstd/Basis encoders · B-rep booleans with tangent faces · a Luau-compatible VM in Rust · AV1 replay pipeline (rav1e).
