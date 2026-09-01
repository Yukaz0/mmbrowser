# mmbrowser

Minimal-memory web browser for Linux. Same engine discipline as any browser,
one different idea: **a tab you are not reading costs zero RAM.**

Target (docs/DECISIONS.md D0): 10 tabs open, ≤5 active → ≤500MB sustained,
vs >1GB in Brave with memory-saver on.

- Read first: `AGENTS.md` (rules) → `docs/ROADMAP.md` (what/when/verify)
- How it works: `docs/IMPLEMENTATION.md`
- Facts the code may rely on: `docs/VERIFIED-API.md` (grep-proven, not remembered)
- Why choices are choices: `docs/DECISIONS.md`

Status: Phase 0 done (toolchain + link check verified). Next: Phase 1 spike — prove destroying a view returns RAM (task 1.4).
Engine: WebKitGTK (system). Language: Rust.
