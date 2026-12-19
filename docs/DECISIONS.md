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
- Browser history, cookies and sessions are separate unchecked findings where they are plain files. Firefox history (`places.sqlite`, which also holds bookmarks) and Firefox cookies are databases and stay blocked.
- Only the Windows thumbnail cache rule may remove `.db` files.
- `/tmp`, `/var/tmp` and `C:\Windows\Temp` are cleaned without the helper (normal users can write there), limited to what the person owns or may delete.
- Administrator actions need a helper installed by the system package; portable builds (AppImage) cannot run them.
- The app's own actions on system packages cannot be undone and say so.

## Window

- One Tauri command, `call(method, params)`, over a plain Rust service (`crates/app`) that is tested without a window.
- Browser tests drive the real service over a loopback bridge that exists only as an example binary; release builds have no such path.
- The helper ships next to the app binary. An AppImage cannot hold it as root, so administrator actions are unavailable there.

## Local advisor and external AI

- `cargo deny` also allows CDLA-Permissive-2.0: the bundled root certificate data used by TLS.
- The local model is softmax regression over 4096 hashed words. No ML dependency; training takes seconds and is reproducible.
- External answers must parse against a closed schema; one unknown id or field discards the whole answer.
- Default external model is `claude-opus-5-5` at low effort with server-side fallbacks; both are sent only for that model, so other models do not reject the request.
- Plain http is accepted only for loopback addresses, and redirects are not followed, so a key cannot be forwarded elsewhere.
