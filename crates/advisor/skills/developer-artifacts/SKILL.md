---
name: developer-artifacts
description: How to judge build output and dependency folders.
---

- node_modules, target, dist, build and virtual environments are rebuilt from a manifest and a lockfile. Without them, say "review".
- Recently modified projects are probably in use: say "review".
- Version control folders, sources, secrets and local databases are "keep".
