#!/usr/bin/env bash
# Fails if any dependency compiles/links C/C++ (pure-Rust policy, DESIGN §19.1).
set -euo pipefail
meta=$(cargo metadata --format-version 1 --locked 2>/dev/null || cargo metadata --format-version 1)
printf '%s' "$meta" | python3 -c "$(cat <<'PY'
import json, sys, os, re
meta = json.load(sys.stdin)
bad = []
banned_build_deps = {"cc", "cmake", "bindgen", "pkg-config", "vcpkg", "autotools"}
# OS-API binding crates: pure-Rust declarations of operating-system APIs (no C/C++ compiled). Allowed by DESIGN §19.1.
# Additions require maintainer approval (label `interface-change`) and must bind an OS/driver API, never a third-party library.
OS_API_ALLOW = re.compile(r"^(windows-sys|windows-targets|windows_[a-z0-9_]+|windows-link|core-foundation-sys|core-graphics-sys|io-kit-sys|mach2|objc2(-.*)?|block2|dispatch2|js-sys|web-sys|android-activity|ndk-sys|jni-sys)$")
allow_sys = set(x for x in os.environ.get("VASTU_ALLOW_SYS", "").split(",") if x)
for p in meta["packages"]:
    name = p["name"]
    if name.endswith("-sys") and name not in allow_sys and not OS_API_ALLOW.match(name):
        bad.append(f"{name}: *-sys crate (links native code)")
    for d in p.get("dependencies", []):
        if d.get("kind") == "build" and d["name"] in banned_build_deps:
            bad.append(f"{name}: build-dependency on {d['name']}")
    if p.get("links") and name not in allow_sys and not OS_API_ALLOW.match(name):
        bad.append(f"{name}: declares links = {p['links']}")
if bad:
    print("Pure-Rust gate FAILED:"); [print("  -", b) for b in sorted(set(bad))]; sys.exit(1)
print(f"Pure-Rust gate passed ({len(meta['packages'])} packages).")
PY
)"
