# AGENTS.md: rules for AI agents contributing to Vastu

You are an AI coding agent working on **Vastu**, a source-available AI agent tool for architecture, engineering and construction (AEC), UAE first: a building described as text becomes a checked 3D model, drawings, IFC (BIM), quantities and rule-check results, in pure Rust.
Read this file fully before changing anything. The design is in `docs/DESIGN.md`; the roadmap is in `docs/ROADMAP.md`.

> Building worlds *with* Vastu (not building Vastu itself)? Use the **Mestri** guide: `agents/mestri/MESTRI.md`. Authoring a house or villa? Start from `vastu new villa-starter` and read `agents/mestri/BUILDINGS-GUIDE.md`.

## 1. Scope of your task
- Work **only** on the issue you were given. If it is unclear or needs an interface change, stop and ask in the issue.
- Keep the PR **≤ 600 changed lines**. Split larger work into follow-up issues.

## 2. Hard rules
1. **Pure Rust.** Don't add `*-sys` crates, `cc`/`cmake`/`bindgen` build steps or C/C++ code. Run `scripts/check-pure-rust.sh`.
2. **Licences.** New dependencies must be MIT/Apache-2.0/BSD/zlib/0BSD. Never copy GPL/LGPL/proprietary code. If you reimplement an algorithm, cite the paper or spec in a doc comment.
3. **Interfaces are owned.** `crates/vastu-core` and `crates/vastu-schema` public APIs change only with maintainer approval (label `interface-change`).
4. **Determinism.** No wall-clock time, OS randomness or `HashMap` iteration order in build outputs. Seeds come from the world seed + node id.
5. **Never fail silently.** Every user-visible failure gets an error code (`E-*`/`W-*`), a location, a message, a fix hint and a test.
6. **JSON contract.** Commands print exactly one JSON document to stdout (`schema_version`, `command`, `ok`, …). Logs go to stderr. The build file is `build.toml` (`--file`); keep the `"world"` key in JSON output as it is.
7. **Don't** edit approved references (`refs/approved/`), relax budgets or tolerances, or disable tests to make CI pass.
8. **No secrets, no network** in builds or tests.

## 3. Commands
```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/check-pure-rust.sh
cargo run -p vastu-cli -- doctor
```

## 4. Definition of done
- [ ] The issue's acceptance criteria are met and demonstrated by tests.
- [ ] fmt, clippy (no warnings), tests and the pure-Rust gate pass locally.
- [ ] New error paths have codes and fix hints; new public items have doc comments.
- [ ] If rendering changed: preview images attached to the PR (`vastu preview` once available).
- [ ] The PR template is filled, including **which agent/model** wrote the code.

## 5. Workstreams (label `ws:*`)
WS1 schema+CLI · WS2 geometry core · WS3 booleans+architecture · WS4 terrain+water · WS5 vegetation · WS6 renderer · WS7 viewer+serve+share · WS8 verify+export. Details: `docs/DESIGN.md` §16.

## 6. Style
Rust 2024 edition, stable toolchain. Prefer clarity over cleverness. `f64` for construction and measurement, `f32` for render data. Errors use `thiserror`-style enums in library crates; the CLI maps them to codes.
