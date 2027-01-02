# Contributing to Osprey

🐛 **Every bug starts with a [GitHub issue](https://github.com/Nimblesite/osprey/issues).** Have your AI agent check it is not a duplicate first.

🏆 **Bug fixes for existing issues are the most welcome contribution.** Link the issue in your pull request.

Contributions are welcome, including vibe-coded ones, but the gates are strict: a pull request merges only when the required `CI` check (lint, static analysis, every test, coverage thresholds) is green. The rules are in [AGENTS.md](AGENTS.md) and [.agents/rules](.agents/rules/). Most importantly, make sure your AI agent follows them; most agents load `AGENTS.md` automatically, and Claude Code also reads the area rules through `.claude/rules`.

## Start by building an app

The best first contribution is a cool app in Osprey. It shows where the language is strong and where it needs work, which is the feedback we want most. Build it with [Osprey Native](https://github.com/Nimblesite/osprey-native): one Osprey app, drawn natively by SwiftUI, WinUI, FerroUI, Android views and the web. Its [first app guide](https://ospreynative.dev/docs/first-app/) walks you through it. See these real apps:

- [Vigil](https://github.com/Nimblesite/vigil)
- [Perception](https://perceptionsynth.studio/)
- [The package manager](https://packages.ospreylang.dev/)

The [installation guide](src/toolchain/website/src/docs/installation.md) lists the toolchain you need.

## One large pull request, not many small ones

🙏 Please bundle related work into one large, comprehensive pull request instead of sending small changes one at a time. Every pull request goes through the whole CI run and a full review, so one big one reaches a release sooner than five small ones. Group its description by change and link each issue it fixes.

## Every change comes with tests

Pull requests without tests are not accepted. Follow the [test rules](.agents/rules/tests.md):

- End-to-end tests that drive real use cases; unit tests only where isolation is needed.
- Many inputs, many assertions.
- For a bug, write the failing test first.
- Never weaken, skip or delete a failing test, or lower a coverage threshold.

## Syntax changes: discuss first

1. Start a conversation in [GitHub Discussions](https://github.com/Nimblesite/osprey/discussions) or on [Discord](https://discord.gg/VvFk7kuBNE).
2. Once it is agreed, open an [issue](https://github.com/Nimblesite/osprey/issues).
3. Then write the pull request.

## License

By contributing, you agree that your contributions and all intellectual property rights in them become the property of NIMBLESITE PTY LTD, which releases Osprey under the [MIT License](LICENSE).
