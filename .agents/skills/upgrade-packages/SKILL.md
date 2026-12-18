---
name: upgrade-packages
description: Upgrade all dependencies/packages to their latest versions for the detected language(s). Use when the user says "upgrade packages", "update dependencies", "bump versions", "update packages", or "upgrade deps".
argument-hint: "[--check-only] [--major] [package-name]"
---

# Upgrade Packages 📦

`--check-only` stops after listing; `--major` takes breaking bumps; a name upgrades just that package.

| Manifest | List | Upgrade (`--major`) |
|---|---|---|
| `src/toolchain/Cargo.toml` (workspace) | `cargo update --dry-run --verbose` | `cargo update` (edit the requirement first) |
| `src/toolchain/{vscode-extension,webcompiler,website}/package.json` | `npm outdated` | `npm update` (`npx npm-check-updates -u && npm install`) |

1. List outdated packages in every manifest first. `--check-only` → report and stop
2. Read the package manager's official docs and each major bump's changelog or migration guide
3. Upgrade; ❌ hand-edited lockfiles, ❌ downgrades except to roll back a broken bump
4. While at it, delete unused deps (`cargo machete`, `depcheck`) and merge overlapping ones ([AGENTS.md](../../../AGENTS.md))
5. Build, lint and test the touched crates and packages; fix breaking changes in the code. ❌ `make ci` here: it runs in `/submit-pr`
6. Commit with explicit paths. Report old → new versions, skipped packages and why, and the check results
