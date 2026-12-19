# Decisions

- `docs/acceptance.toml` carries the last closed phase. Criteria due later print as `PENDING`, so each phase can close green without weakening the final gate: `release-check` requires phase 7.
- Criteria that only run elsewhere list their CI jobs under `ci` and print as `CI`.
- The secret scan is part of `xtask`; no external scanner to install.
- Toolchain pinned to Rust 1.100.1 in `rust-toolchain.toml`.
