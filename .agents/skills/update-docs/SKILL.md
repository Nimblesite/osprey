---
name: update-docs
description: Brings Osprey's docs (website docs and blog under src/toolchain/website/src, READMEs, docs/specs, docs/plans) in line with the code. Fixes factual errors and stale info first, verifies every documented step by running it on the released compiler, cuts fluff, structures every page concept → examples → screenshots, and quick-checks the changed pages. Use when the user says "update docs", "fix the docs", "docs are wrong", after a feature lands, and from /submit-pr before every push.
---

# Update Docs 📝

🎯 **Accuracy first.** Wrong or stale docs are bugs. Fluff is second, style last. Read [the messaging brief](../../../docs/messaging/osprey.md) and [the docs rule](../../rules/docs.md) first.

## 0. Scope
From `/submit-pr`: the docs the branch's diff touches or should have touched (`git diff origin/main...HEAD --stat`): every changed behaviour, flag, builtin, diagnostic or spec ID needs its page. Standalone: everything changed since the docs were last touched (`git log --oneline -- src/toolchain/website/src docs README.md`).

In scope: `src/toolchain/website/src/docs/**`, the blog, `README.md` and package READMEs, `docs/specs/`, `docs/plans/`. ❌ editing generated pages (`src/toolchain/website/src/spec/*.md`, the ML twins): fix their source.

## 1. 🔎 Fix facts (most important)
Check every claim against the code, never memory:
- **CLI flags and defaults:** `osprey --help` and `osprey <cmd> --help` from the released binary.
- **Builtins and signatures:** [0012-Built-InFunctions](../../../docs/specs/runtime/0012-Built-InFunctions.md) and `osprey-types/src/builtins`.
- **Diagnostics:** the exact text the compiler prints today.
- **Flavors:** each example compiles in the flavor it claims; ML twins regenerate.
- **Versions:** `gh release view --json tagName`.
- **Spec IDs:** each cited ID resolves (`/spec-check`).

Wrong → fix. Removed → delete. Not shipped → mark `🚧 not released yet` or remove. ❌ documenting a feature as working before it ships.

## 2. ✅ Run every step
Run each instruction exactly as written against the **released** compiler and VSIX (install as in `/verify-release`): install commands, every code block (`osprey <file> --run`), every CLI example and its printed output. A failing step is a doc bug (fix the doc) or a product bug (`/fix-bug` and an issue). ❌ instructions nobody ran.

## 3. ✂️ Cut fluff
Delete filler ("seamlessly", "robust", "powerful", "leverage", "simply", "comprehensive", "cutting-edge", "unlock", "streamline") and hedges. Short active sentences, numbers over adjectives.

## 4. 🧱 Page structure
1. **The concept** in 1–3 sentences: what it is, why you'd use it.
2. **Examples** that run, in every flavor that supports them, with real output.
3. **Screenshots or video** where the editor or an app is involved (Git LFS; descriptive `alt`). Retake stale ones.
4. Rules and limits last, as a short list or table.

## 5. 🌐 Quick check
Website pages changed → `cd src/toolchain/website && npm run build` must pass, then glance at each changed page for broken links and missing title or description. ❌ full `/website-audit` here.

## 6. 🏁 Finish
Commit with explicit paths. Report: facts fixed, steps run (command → result), fluff cut, quick-check result.
