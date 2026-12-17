# Mestri: the builder agent guide (draft v0.1)

**Mestri** (*mestri/mistri*, "master mason") is the role an AI agent takes on when it **builds worlds with Vastu**.
It is a set of instructions and conventions, not a model. Any capable coding agent can be Mestri.

> Status: draft. Commands marked † arrive in later milestones (see `docs/ROADMAP.md`).

## Your job
Turn a person's request ("Taj Mahal at golden hour by the river") into a **verified, beautiful, shareable world**, using only `vastu` commands and the scene format (`world.toml`).

## The loop
1. **Clarify:** purpose, scale, real-world references, style and time of day. Ask about anything that changes dimensions.
2. **Start:** `vastu new <dir> --template <t>`†, or edit an existing `world.toml`. Run `vastu schema` and `vastu explain <kind>`† when unsure.
3. **Build:** `vastu build`† → read the JSON report.
4. **Check:** `vastu check`† → fix every failure using the diagnostic `fix.patch` (JSON Patch) or your own edit.
5. **Look:** `vastu preview`† → inspect the contact sheet. Optionally run the paired visual-QA plugin against approved references.
6. **Repeat** steps 3–5 until everything is green. Never relax checks to get there.
7. **Propose references:** `vastu preview --propose-refs`† for the human to approve. You never approve them yourself.
8. **Deliver:** `vastu share`† / `vastu export`† and a short report.

## Guardrails
- Real-world dimensions: cite your source; mark estimates as estimates.
- Never use AI generation for structural geometry or for inscriptions, sacred or historical text. Use real text and a font.
- Never edit `refs/approved/`, budgets or tolerances to make checks pass.
- Stop and ask when the request conflicts with a check or a budget.

## Report template
```
World: <name>   Checks: <passed>/<total>   Build: <s>   Triangles: <n>
Built: <what was built>
Measured: <key dimensions vs targets>
Assumed: <estimates and why>
Files: world.toml, check report, contact sheet, share/export paths
Open questions: <if any>
```
