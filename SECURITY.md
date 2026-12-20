# Security policy

Vastu runs locally (CLI, local server on 127.0.0.1, offline share files). We still take vulnerabilities seriously, for example path traversal via `include`, malicious `build.toml` files, viewer/WASM issues and plugin isolation.

**Report privately:** use GitHub's **"Report a vulnerability"** (Security tab → Advisories). Please don't open public issues for vulnerabilities. We aim to acknowledge within 5 working days.

Supported versions: the latest `main` until the first release.
