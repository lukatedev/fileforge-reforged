# Contributing

Open an issue before a large change. Build and test instructions are in [docs/development.md](docs/development.md).

- `cargo xtask verify` must pass.
- Tests that delete, move or change anything use only temporary folders, containers or CI runners.
- A new cleanup rule needs a matching example, a counterexample, texts in English and Spanish and, when one exists, the official source.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
- Contributions are licensed under GPL-3.0-only.
