# Contributing to Vastu

Thank you for helping build Vastu. This project is designed so that **people working with AI coding agents** can contribute in small, verifiable steps. You don't need a paid agent: any capable coding agent works, including free tiers and local models. Check each provider's current terms.

## Ways to help
- **Code:** pick an issue (below).
- **Design:** comment on [`docs/DESIGN.md`](docs/DESIGN.md) via issues or Discussions; propose changes with an RFC (`docs/rfcs/`).
- **Test worlds:** write `build.toml` scenes that break things (once M1 lands); they become regression fixtures.
- **Hardware:** run the GPU/phone test suite on devices we don't have (NVIDIA/AMD GPUs, Android/iOS phones).
- **Reference art:** approve or critique "beautiful by default" reference frames.

## Licence and CLA
Vastu is source-available under the PolyForm Noncommercial License, and ElephantClock offers commercial licences ([COMMERCIAL.md](COMMERCIAL.md)). To keep that possible, every contribution is made under the [Contributor License Agreement](CLA.md): you keep your copyright and grant ElephantClock the right to distribute your contribution under these and commercial terms. Tick the CLA box in the pull request.

## Workflow
1. **Find work:** issues labelled [`agent-ready`](https://github.com/elephantclock/vastu/issues?q=is%3Aopen+label%3Aagent-ready) have a clear scope, files to touch and acceptance criteria. `good-first-issue` marks small ones.
2. **Claim it:** comment on the issue. Claims lapse after 7 days without a PR or an update.
3. **Point your agent at [`AGENTS.md`](AGENTS.md)** and the issue. Agents must follow it.
4. **Branch and PR:** `ws<N>/<short-name>`. Keep PRs **≤ 600 changed lines**; split bigger work.
5. **Checks must pass:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `scripts/check-pure-rust.sh`. If you touch rendering, include preview images.
6. **Review:** a maintainer reviews every PR. Interface changes (`vastu-core`, `vastu-schema`) need maintainer sign-off.

## Rules that keep Vastu trustworthy
- **Pure Rust.** No `*-sys` crates, no `cc`/`cmake` build scripts, no linked C/C++. CI enforces this.
- **Licences:** dependencies must be MIT, Apache-2.0, BSD, zlib or 0BSD. Never copy code from GPL/LGPL or proprietary sources. Reimplement from public specs or papers and cite them.
- **Every failure path** gets an error code, a fix hint and a test.
- **Don't** update approved reference images, relax budgets or tolerances, or change public interfaces without maintainer approval.
- **Disclose AI assistance** in the PR template (which agent/model). AI-written code is welcome; unreviewed code is not.
- **Inscriptions and real-world text** come from real sources, never generated.

## Development setup
```bash
# Rust stable (see rust-toolchain.toml)
git clone https://github.com/elephantclock/vastu && cd vastu
cargo build && cargo test
./scripts/check-pure-rust.sh
cargo run -p vastu-cli -- doctor
```

## Decisions and RFCs
Significant changes (scene format, CLI contract, new dependencies, architecture) go through a short RFC: copy `docs/rfcs/0000-template.md`, open a PR and discuss. Maintainers decide; see [`GOVERNANCE.md`](GOVERNANCE.md).

## Code of conduct
By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).
