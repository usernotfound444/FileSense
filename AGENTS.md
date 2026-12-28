# FileSense development

## Scope

Work in this project directory. Do not modify unrelated projects or install system-wide prerequisites without approval. Preserve existing user files.

## Implementation

Keep filesystem validation and operation safety in Rust. Treat all frontend paths as untrusted. Use synthetic temporary files for tests. Never add permanent cleanup, telemetry, shell execution or automatic destructive defaults.

Keep new automation rules in preview mode. Journal file changes and verify identities during undo. Preserve the user’s offline-first workflow.

## Verification

Run formatting, Clippy, Rust tests, TypeScript checking, frontend lint and tests, and the production build. Record packaging status and blockers in BUILD_STATUS.md. Use Git checkpoints after major milestones.

Keep scan exclusions and index health accurate. Test migrations with synthetic databases. Audit the Git index and reachable history before publication. Keep release binaries in release assets and preserve repository visibility and history.

