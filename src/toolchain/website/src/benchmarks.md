---
layout: page.njk
wide: true
title: Benchmarks
description: Time and peak memory for Osprey, Rust, C, C#, Dart, TypeScript on Node.js, Codon, OCaml and Haskell on small programs, with the CPU, OS, versions and Osprey commit on every table.
date: "git Last Modified"
tags: ["benchmarks", "performance"]
author: "Christian Findlay"
---

{% include "benchmarks-tables.html" %}

<script type="module">
import { initTabs } from "/js/tabs.mjs";
initTabs(document.querySelector('[aria-label="Benchmark results"]'));
</script>
