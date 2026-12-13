---
layout: page.njk
title: "An Accessibility Tree AI Agents Can Drive: Automated UI Testing by Label"
excerpt: "Computer-use agents squint at screenshots; browser agents read the page's accessibility tree. Osprey's UI machines give every native control a role and a label, so tests and agents find the Play button by name and press it with real pointer events, with no window, browser or device."
description: "What an accessibility tree is, why AI agents and automated UI tests work better from one than from screenshots, and how Osprey's UI machines and @osprey/uitest drive a native app by label with no window, shown on a Chromecast player."
date: 2026-11-01
tags: ["blog", "ui-testing", "accessibility", "ai-agents", "osprey-native", "testing"]
author: "Christian Findlay"
readingTime: 1
image: /assets/images/blog/accessibility-tree-ui-testing.png
imageWebp: /assets/images/blog/accessibility-tree-ui-testing.webp
imageAlt: "A luminous glass tree with colorful control-shaped leaves and a golden selection arc."
---

There are two ways for software to use an interface it did not write: guess from pixels, or read the **accessibility tree**, the list of controls a screen reader announces, each with a role and a label. Osprey's UI machines give every native control a role and a label, so tests and AI agents find the Play button by name and press it with real pointer events, with no window, browser or device.

{% figure "/assets/images/blog/ui-machine-accessibility-tests.png", "player.machine.json declarative UI machine alongside casting/test/main.ospml driving controls by accessible label through @osprey/uitest", "player.machine.json declares each control's role and label so @osprey/uitest drives the app with real pointer events and no window." %}

That framework, `@osprey/native`, and its `@osprey/uitest` package now live in their own repository, [Osprey Native](https://ospreynative.dev/). Read how it works there:

- [Testing and accessibility](https://ospreynative.dev/docs/testing-and-accessibility/): roles, labels, and driving an app by label.
- [Accessibilitymaxxing for AI agents](https://ospreynative.dev/blog/2026-11-20-accessibilitymaxxing-for-ai-agents/): the same tree, for agents.
