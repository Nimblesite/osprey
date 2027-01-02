---
layout: page
title: "Osprey tutorials: learn to program in Osprey"
description: "Learn Osprey by building: a first app that finds your subscriptions, effects for I/O, static types in Python flavor, Express in TypeScript flavor, UI tests by label and CPU profiling."
permalink: /docs/tutorials/
tags: [tutorials, video]
---

Each tutorial builds or changes a real program from the repository. The videos show the files, run them and make one change; every video has captions, chapters and a transcript.

## Start here

**[Build your first app](/docs/my-first-app/)** in VS Code. It finds the subscriptions in your bank statement and adds up what they cost a year.

{% videoCard "first-app", "/docs/my-first-app/" %}

## Effects for I/O: a Chromecast sender you can test with no TV

One effect carries every byte the sender reads or writes. The app answers it with the network; the tests answer it with a fake TV.

{% videoCard "chromecast-from-mac", "/docs/tutorials/chromecast-from-mac/" %}

## Static types in Python flavor, with no type hints

Osprey infers every type in Python-flavor code and stops a wrong call before the program runs, on a five-line sample and on a 1,262-line Chromecast sender.

{% videoCard "static-typing-python", "/docs/tutorials/static-typing-python/" %}

## Express on Osprey, in TypeScript flavor

Serve the Express README example as a native binary, then measure it against Express on Node.js.

{% videoCard "express-typescript", "/docs/tutorials/express-typescript/" %}

## Testing in Osprey

Write tests with `test` and `expect`, run them in VS Code or with `osprey test`, measure line coverage, and isolate external services with effect handlers when you have to.

{% videoCard "testing", "/docs/testing/" %}

## Profile CPU time and check for leaks

Find the hottest functions and lines with the VS Code profiler, then check a program for leaks with ARC.

{% videoCard "profiler", "/docs/profiling/" %}

## More

- [Proof films](/docs/proofs/): six topics, each with a cut for programmers and one for mathematicians.
- [Osprey Native guides](https://ospreynative.dev/): Mac, Windows, iPhone, Android and web apps.
