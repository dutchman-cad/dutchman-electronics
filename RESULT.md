PR: https://github.com/dutchman-cad/dutchman-electronics/pull/373 (draft, replaces #290)
Proved: 13 Python tests pass locally; workflow YAML parses; main's checks (fuzz fmt/clippy, altium-diff tests, clippy --locked, Eagle fixtures) kept.
Left: fmt, clippy, cargo tests and wall-time measurement need GitHub CI (no cargo here).
