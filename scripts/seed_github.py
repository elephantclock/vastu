#!/usr/bin/env python3
"""Seed GitHub tracking for elephantclock/vastu: labels, milestones, starter issues, project board.
Idempotent: skips labels/milestones/issues that already exist (matched by name/title).
Usage: python3 scripts/seed_github.py [--repo elephantclock/vastu] [--dry-run] [--no-project]
Needs: gh CLI authenticated with scopes repo (+ project for the board)."""
import argparse, json, subprocess, sys

LABELS = {
    # type
    "type:task": ("2D3628", "Scoped unit of work"), "type:bug": ("913D3D", "Something is wrong"),
    "type:feature": ("C06E3F", "New capability"), "type:research": ("8A7A5A", "Investigation / spike"),
    "type:docs": ("E8DCC6", "Documentation"),
    # status
    "status:triage": ("D0C9BB", "Needs triage"), "status:blocked": ("913D3D", "Blocked by another issue or decision"),
    # flow
    "agent-ready": ("C29B40", "Clear scope + acceptance criteria; one agent session"),
    "good-first-issue": ("7FA36B", "Small and well-contained"), "needs-human": ("C06E3F", "Needs a human decision, device or approval"),
    "interface-change": ("913D3D", "Touches vastu-core / vastu-schema public API"), "pure-rust-gap": ("2D3628", "Reimplement a missing capability in Rust"),
    # workstreams
    "ws:1-schema-cli": ("3E4A37", "WS1 schema + CLI"), "ws:2-geometry": ("3E4A37", "WS2 geometry core"),
    "ws:3-booleans-arch": ("3E4A37", "WS3 booleans + architecture"), "ws:4-terrain-water": ("3E4A37", "WS4 terrain + water"),
    "ws:5-vegetation": ("3E4A37", "WS5 vegetation"), "ws:6-renderer": ("3E4A37", "WS6 renderer"),
    "ws:7-viewer-share": ("3E4A37", "WS7 viewer + serve + share"), "ws:8-verify-export": ("3E4A37", "WS8 verify + export"),
    "ws:infra": ("3E4A37", "CI, tooling, repo"),
}

MILESTONES = [
    ("M0 Skeleton", "Workspace, CI, pure-Rust gate, report types, error codes, schema/validate/doctor"),
    ("M1 Geometry + build", "Primitives, arches, robust booleans, build graph + cache, glTF; Taj structures within ±1 cm"),
    ("M2 Terrain, water, vegetation", "Heightfields, pads, rivers, trees with impostors, scatter, budgets"),
    ("M3 Renderer + preview", "wgpu PBR, shadows, sky, water, foliage, headless capture, image regression"),
    ("M4 Viewer, live reload, share", "WASM viewer, measure tool, watch < 1 s, share HTML ≤ 60 MB"),
    ("M5 Lovable polish", "Look presets, templates, replay, explain, Mestri guide + subagent"),
    ("M6 Hardening", "Known-bad fixtures, cross-OS determinism, perf budgets, Unreal adapter, launch demo"),
]

def T(title, ms, labels, context, acceptance, scope="See DESIGN.md section referenced above.", depends=""):
    body = (f"### Context\n{context}\n\n### Scope\n{scope}\n\n### Acceptance criteria\n" +
            "\n".join(f"- [ ] {a}" for a in acceptance) +
            (f"\n\n### Depends on\n{depends}" if depends else "") +
            "\n\n---\n_Follow [AGENTS.md](../blob/main/AGENTS.md). Comment to claim._")
    return {"title": title, "milestone": ms, "labels": labels, "body": body}

M = [m[0] for m in MILESTONES]
ISSUES = [
    # M0
    T("[infra] Workspace crates stubs per DESIGN §8.1", M[0], ["type:task", "ws:infra", "agent-ready", "good-first-issue"],
      "Create empty library crates vastu-core, vastu-schema, vastu-geom, vastu-terrain, vastu-veg, vastu-material, vastu-build, vastu-verify, vastu-render, vastu-viewer, vastu-serve, vastu-export with crate docs.",
      ["All crates compile in the workspace", "Each has a crate-level doc comment stating its responsibility", "CI green; pure-Rust gate passes"]),
    T("[core] JSON report envelope + error/diagnostic types", M[0], ["type:task", "ws:1-schema-cli", "agent-ready", "interface-change"],
      "DESIGN §6.1 and §10: every command emits {schema_version, command, ok, ...}; diagnostics carry code, severity, node, source, message, fix {explain, patch}.",
      ["Types in vastu-core with serde serialisation", "Golden JSON tests for a success and a failure document", "Exit code mapping (0-5) documented and tested"]),
    T("[core] Error code registry + `vastu explain <code>`", M[0], ["type:task", "ws:1-schema-cli", "agent-ready"],
      "DESIGN §10.3: initial code families E-SCHEMA, E-GEOM/W-GEOM, E-BOOL/W-BOOL, W-FLOAT, E-BUDGET, E-IMAGE, E-ENV.",
      ["Registry with code, title, explanation, example, fix hint", "`vastu explain E-SCHEMA-001` prints markdown (tty) / JSON (pipe)", "Test: every registered code has a non-empty fix hint"]),
    T("[schema] build.toml model v0 + JSON Schema (`vastu schema`)", M[0], ["type:task", "ws:1-schema-cli", "agent-ready", "interface-change"],
      "DESIGN §7: [world], [look], [terrain], [[water]], [[structure]] (box, prism, lathe first), [[camera]], [checks].",
      ["serde model + schemars JSON Schema", "`vastu schema` outputs the schema", "Round-trip test of Appendix A subset"]),
    T("[schema] `vastu validate` with source locations", M[0], ["type:task", "ws:1-schema-cli", "agent-ready"],
      "Parse + schema + reference checks (unique ids, path references) with file:line:col in diagnostics.",
      ["Duplicate id -> E-SCHEMA with location", "Unknown field -> E-SCHEMA with suggestion", "< 200 ms on Appendix A"], depends="JSON report envelope; build.toml model"),
    T("[infra] CI: determinism job scaffold + rust-cache tuning", M[0], ["type:task", "ws:infra", "agent-ready"],
      "Prepare a CI job that runs a command 3x and compares output hashes (used from M1).",
      ["Reusable script scripts/determinism.sh", "Documented in CONTRIBUTING"]),
    # M1
    T("[geom] Mesh type with provenance + weld/clean utilities", M[1], ["type:task", "ws:2-geometry", "agent-ready", "interface-change"],
      "DESIGN §9.1 representation: indexed triangles, per-corner normals/UVs, material id, node provenance.",
      ["Mesh type + builder API", "Weld, remove degenerate/sliver triangles, manifold check", "Property tests (proptest) for invariants"]),
    T("[geom] Prism with constrained triangulation (concave outlines)", M[1], ["type:task", "ws:2-geometry", "agent-ready"],
      "Lesson from prototype: fan triangulation filled concave outlines. Prism must handle concave polygons correctly.",
      ["U-shape and spandrel outlines triangulate correctly", "Volume equals area x depth within 1e-9 relative", "Self-intersecting outline -> E-GEOM"]),
    T("[geom] Lathe/revolve with named profiles (onion, bulb, bell, cone)", M[1], ["type:task", "ws:2-geometry", "agent-ready"],
      "Domes, finials, columns. Catmull-Rom resampling, pole handling, smooth normals.",
      ["Closed, watertight output", "Height and max radius match parameters within 1 mm", "Named profiles documented with images"]),
    T("[geom] Sweep along path (rotation-minimising frames)", M[1], ["type:task", "ws:2-geometry", "agent-ready"],
      "Mouldings, railings, cornices.", ["Closed paths produce watertight rings", "No twisting on 3D paths (RMF test)"]),
    T("[research] csgrs integration spike: compile time, binary size, robustness (risk R3)", M[1], ["type:research", "ws:3-booleans-arch", "agent-ready"],
      "csgrs has very large crates. Measure cost and pick the minimal sub-crates.",
      ["Report: clean build time, incremental time, binary size delta", "Boolean robustness on 20 architectural fixtures", "Recommendation: depend / subset / fork"]),
    T("[arch] Boolean pipeline: self-union cutters, W-BOOL-001, E-BOOL-002", M[1], ["type:task", "ws:3-booleans-arch", "agent-ready"],
      "DESIGN §7.4 boolean policy. Prototype bug: overlapping coplanar cutters were skipped silently.",
      ["Cutters merged before subtraction", "Cutter removing nothing -> W-BOOL-001 with location", "Non-watertight result -> E-BOOL-002 naming faces", "Regression fixture: overlapping coplanar arch cutters"], depends="csgrs spike; mesh type"),
    T("[arch] Openings: pointed/round/rect arches with frame steps and hoods", M[1], ["type:task", "ws:3-booleans-arch", "agent-ready"],
      "Mughal pointed arch (equilateral), frame_steps, half-dome hood (sphere ∩ half-space).",
      ["Arch apex = spring + 0.866·width within 1 mm", "Hood only above springing line", "Fixtures render-free (mesh hashes)"], depends="Boolean pipeline"),
    T("[build] Build graph with content-hash cache + event log", M[1], ["type:task", "ws:infra", "agent-ready", "interface-change"],
      "DESIGN §8.2, §8.4, §9.7: nodes, input hashes (blake3), cached outputs, deterministic merge, events for replay.",
      ["Unchanged nodes are cache hits", "Same input -> identical output hash x3", "Event log JSON lines"]),
    T("[export] glTF 2.0/GLB writer (metres, PBR, instancing, provenance extras)", M[1], ["type:task", "ws:8-verify-export", "agent-ready"],
      "DESIGN §11.", ["Validates with the Khronos glTF validator", "Opens in Blender with correct scale/orientation", "EXT_mesh_gpu_instancing for scatter"]),
    T("[verify] bounds/measure checks + `vastu measure`", M[1], ["type:task", "ws:8-verify-export", "agent-ready"],
      "DESIGN §7.5 bounds and asserts; L7.", ["Taj structures within ±1 cm", "`vastu measure dome` JSON output", "Failing bound -> check report with target/actual"]),
    # M2
    T("[terrain] Heightfield + noise layers + pads under structures", M[2], ["type:task", "ws:4-terrain-water", "agent-ready"],
      "Prototype bug: walls floated above lowered terrain. Pads auto-flatten under structures.",
      ["W-FLOAT fixture fails without pads, passes with", "2 m resolution near, coarser LOD far"]),
    T("[terrain] Rivers: spline channel, banks, water surface", M[2], ["type:task", "ws:4-terrain-water", "agent-ready"],
      "DESIGN §9.2.", ["Width/depth match parameters", "Sandy bank material by height/slope"]),
    T("[veg] Procedural trees (space colonisation): cypress + broadleaf", M[2], ["type:task", "ws:5-vegetation", "agent-ready"],
      "Prototype lesson: leaves vanished at distance (Nanite foliage). Need LODs + impostors.",
      ["Triangle budgets per LOD", "Deterministic per seed", "Silhouette regression: leaves present at all LODs"]),
    T("[veg] Scatter: along paths, areas (Poisson), grids, exclusions", M[2], ["type:task", "ws:5-vegetation", "agent-ready"],
      "DESIGN §9.3.", ["Cypress rows along canals match Appendix A", "Instances share meshes"]),
    # M3
    T("[render] wgpu forward PBR + sun shadows + sky + fog (headless capture)", M[3], ["type:task", "ws:6-renderer", "agent-ready"],
      "DESIGN §9.5; one renderer for preview, native and WASM.", ["Headless PNG capture on macOS/Linux/Windows CI", "Look preset golden_hour"]),
    T("[verify] Image regression (SSIM + perceptual) vs approved refs", M[3], ["type:task", "ws:8-verify-export", "agent-ready"],
      "DESIGN §13.2; humans approve references.", ["`--update-refs` refused in CI", "Known-bad fixtures detected"]),
    T("[needs-human] Approve Taj reference frames (front, aerial)", M[3], ["needs-human"],
      "A maintainer approves 'beautiful by default' reference frames.", ["Frames committed to refs/approved by a maintainer"]),
    # M4
    T("[viewer] WASM viewer (WebGPU + WebGL2 fallback), walk/fly/orbit", M[4], ["type:task", "ws:7-viewer-share", "agent-ready"],
      "DESIGN §5.2, §9.6.", ["Runs in Chrome/Safari desktop", "Phone controls", "60 fps tier 3 on Taj"]),
    T("[serve] `vastu watch`: live patches over WebSocket (< 1 s)", M[4], ["type:task", "ws:7-viewer-share", "agent-ready"],
      "DESIGN L3.", ["Single-structure edit -> viewer update < 1 s", "Camera preserved"]),
    T("[share] Single-file HTML bundle ≤ 60 MB", M[4], ["type:task", "ws:7-viewer-share", "agent-ready"],
      "DESIGN L4.", ["Offline in Safari/Chrome + iOS + Android", "Size report"]),
    # M5
    T("[replay] Build timelapse: HTML + PNG + AV1 (rav1e)", M[5], ["type:task", "ws:6-renderer", "agent-ready", "pure-rust-gap"],
      "DESIGN §9.7, D3: pure-Rust video.", ["Deterministic 10-20 s timelapse", "MP4/WebM via rav1e + pure-Rust muxer"]),
    T("[mestri] Mestri guide + subagent validated on templates", M[5], ["type:task", "type:docs", "agent-ready"],
      "DESIGN §3.1.", ["Mestri builds each template from a one-line request to green checks", "Report template produced"]),
    # Research / pure-Rust gaps
    T("[research] Pure-Rust ETC2/ASTC texture encoders", "M6 Hardening", ["type:research", "pure-rust-gap", "ws:6-renderer"],
      "D2: mobile texture formats without C/C++.", ["Survey of specs/papers", "Prototype encoder with PSNR report"]),
    T("[research] B-rep booleans with tangent faces (truck) – feasibility", "M6 Hardening", ["type:research", "pure-rust-gap", "ws:3-booleans-arch"],
      "Phase 1 exact CAD; truck lacks tangent-face booleans.", ["Literature summary", "Test corpus of tangent cases", "Plan + estimate"]),
]

def gh(args, check=True, input=None):
    r = subprocess.run(["gh"] + args, capture_output=True, text=True, input=input)
    if check and r.returncode != 0:
        raise RuntimeError(f"gh {' '.join(args[:3])}: {r.stderr.strip()[:300]}")
    return r.stdout

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--repo", default="elephantclock/vastu")
    ap.add_argument("--dry-run", action="store_true"); ap.add_argument("--no-project", action="store_true")
    a = ap.parse_args(); repo = a.repo
    if a.dry_run:
        print(json.dumps({"labels": len(LABELS), "milestones": len(MILESTONES), "issues": len(ISSUES)}))
        return
    have = {l["name"] for l in json.loads(gh(["label", "list", "-R", repo, "--limit", "200", "--json", "name"]))}
    for name, (color, desc) in LABELS.items():
        if name not in have:
            gh(["label", "create", name, "-R", repo, "--color", color, "--description", desc])
    ms = {m["title"]: m["number"] for m in json.loads(gh(["api", f"repos/{repo}/milestones?state=all&per_page=100"]))}
    for title, desc in MILESTONES:
        if title not in ms:
            gh(["api", f"repos/{repo}/milestones", "-f", f"title={title}", "-f", f"description={desc}"])
    existing = {i["title"] for i in json.loads(gh(["issue", "list", "-R", repo, "--state", "all", "--limit", "500", "--json", "title"]))}
    created = []
    for it in ISSUES:
        if it["title"] in existing:
            continue
        args = ["issue", "create", "-R", repo, "--title", it["title"], "--body", it["body"], "--milestone", it["milestone"]]
        for l in it["labels"]:
            args += ["--label", l]
        created.append(gh(args).strip())
    print(json.dumps({"created_issues": len(created), "urls": created[:5]}))
    if a.no_project:
        return
    owner = repo.split("/")[0]
    proj = json.loads(gh(["project", "create", "--owner", owner, "--title", "Vastu roadmap", "--format", "json"]))
    num = proj["number"]
    gh(["project", "link", str(num), "--owner", owner, "--repo", repo])
    for f, opts in (("Workstream", "WS1,WS2,WS3,WS4,WS5,WS6,WS7,WS8,infra,research"),):
        gh(["project", "field-create", str(num), "--owner", owner, "--name", f, "--data-type", "SINGLE_SELECT", "--single-select-options", opts])
    urls = [i["url"] for i in json.loads(gh(["issue", "list", "-R", repo, "--state", "open", "--limit", "500", "--json", "url"]))]
    for u in urls:
        gh(["project", "item-add", str(num), "--owner", owner, "--url", u], check=False)
    print(json.dumps({"project_number": num, "items": len(urls)}))

if __name__ == "__main__":
    main()
