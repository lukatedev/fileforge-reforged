# Progress

## Phase 0: base

Workspace, `cargo xtask verify`, `release-check`, CI for three systems, `SPEC.md`.

Status: closed. `cargo xtask verify` PASS.

## Phase 1: engine

`core`: scan, policy, plan with confirmed hash, journal, quarantine, restore, recovery. CLI: scan, explain, plan, apply, restore. Criteria A01-A08.

Status: closed. `cargo xtask verify` PASS locally; see CI for Windows and macOS.

## Phase 2: FileForge features

Categories catalog, filters, tags, exclusions, rules, organizer with undo, empty folders, duplicates, watcher, settings and profiles, CSV and HTML export. R01-R15.

Status: closed. `cargo xtask verify` PASS locally; see CI for Windows and macOS.

## Phase 3: system

Cleanup catalogs for Linux, Windows and macOS, system actions from a fixed table, privileged helper, startup entries, installed programs, running-app check, quarantine expiry. A09-A13.

Status: closed. `cargo xtask verify` PASS locally; A11 also runs in the `containers` CI job.

## Phase 4: AI

`advisor`: local classifier with `cargo xtask train`, model card, Anthropic and OpenAI-compatible providers, keychain storage, fixed base prompt, three skills. A14-A18.

Status: closed. `cargo xtask verify` PASS locally. Not exercised against a real provider: tests use a local server. On kinds of folder unseen in training the local model is wrong often (see `MODEL_CARD.md`).

## Phase 5: window

Eight screens in two languages and two themes over `crates/app`. A19-A21 by browser tests against the real service on temporary data, A22 by the `installed` CI job. Screenshots reviewed by hand.

Status: `cargo xtask verify` PASS locally. The Linux package was built and started on the development machine. CI run 50533116251 green on the three systems and the four installers.

## Phase 6: audit

A clean-context review found no critical issue, 3 high, 4 medium and 11 low. Fixed: all high (imported profiles starting a watcher, profile export replacing files, test bridge open to any web page), the medium ones on stale previews, the API key following a changed address and the shared quarantine folder, and the low ones. Window features it listed as missing are now there.

Accepted as a limit: system commands (Docker, Flatpak, Homebrew, Recycle Bin) are confirmed by what kind of data they remove, not item by item.

## Phase 7: publishing

README in English and Spanish, guides, Release workflow, installers built and then installed and started on separate clean runners (.deb, AppImage, .rpm in a Fedora container, NSIS, two .dmg). The README build and command line examples run in CI.

Not tried on real Windows or macOS computers. Admin actions, the external AI against a real provider, and the unsigned-installer warnings were not exercised.

## 0.1.0 published

`RELEASE_CHECK: PASS v0.1.0`. The first draft carried two packaging tools as extra assets; they were removed and `SHA256SUMS` rewritten before publishing, and the workflow now collects only the app's installers.
