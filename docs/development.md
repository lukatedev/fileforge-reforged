# Development

Needs rustup, Node 26, pnpm, [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and, on Linux, the WebKitGTK 4.1, GTK 3 and librsvg development packages.

```console
$ cd apps/desktop && pnpm install && pnpm exec playwright install chromium && cd ../..
$ cargo xtask verify
$ cd apps/desktop && pnpm tauri dev
```

`cargo xtask verify` runs formatting, lints, the dependency audit, the interface build, a secret scan, all tests and the acceptance list in `docs/acceptance.toml`. Browser tests drive the real engine on temporary data through `crates/app/examples/bridge.rs`, which is not part of the app.

A release is a tag `vX.Y.Z`. The Release workflow builds the installers, starts each one on a clean runner and leaves a draft with checksums, an SBOM and provenance. After publishing it, `cargo xtask release-check` verifies the result.
