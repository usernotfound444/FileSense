# Contributing

Report reproducible issues using the GitHub issue templates. Include the version, Windows build and steps to reproduce. Remove personal filenames, paths and logs before attaching evidence.

For code changes, use a focused branch and include tests for filesystem safety and user-facing behavior. Run the checks in [DEVELOPMENT.md](DEVELOPMENT.md). Use synthetic files in project-local temporary directories for tests.

File operations must remain preview-first, validated in Rust and journaled. Never add automatic permanent deletion, telemetry or unreviewed overwrites.
