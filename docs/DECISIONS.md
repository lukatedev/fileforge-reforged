# Decisions

- `docs/acceptance.toml` carries the last closed phase. Criteria due later print as `PENDING`, so each phase can close green without weakening the final gate: `release-check` requires phase 7.
- Criteria that only run elsewhere list their CI jobs under `ci` and print as `CI`.
- The secret scan is part of `xtask`; no external scanner to install.
- Toolchain pinned to Rust 1.100.1 in `rust-toolchain.toml`.
- Quarantine only moves with a rename on the same disk, so content, dates and permissions cannot be lost. Other disks use `.fileforge-quarantine` at their highest writable folder; if none, the item is skipped.
- Databases, keys and virtual machine images are blocked by extension everywhere, even inside caches.
- A target holding anything protected is rejected whole.
- Duplicate strategies are "quarantine" or "move to a folder". Direct deletion of personal files is gone, and "keep largest/smallest" is meaningless for identical files.
- The watcher never replaces files: the overwrite setting becomes rename there.
- One extension catalog (`catalog/extensions.toml`), 24 categories, 506 extensions, generated once from the old data without duplicates.
- Boost Software License 1.0 is allowed (GPL compatible).
