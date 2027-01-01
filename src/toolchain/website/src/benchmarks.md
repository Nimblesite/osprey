---
layout: page.njk
wide: true
title: Benchmarks
description: Time and peak memory for Osprey, Rust, C, C#, Dart, TypeScript on Node.js, Codon, Blood, Rattle, OCaml and Haskell on small programs, with every recorded run and its CPU, OS, versions and Osprey commit.
date: "git Last Modified"
tags: ["benchmarks", "performance"]
author: "Christian Findlay"
---

{% include "benchmarks-tables.html" %}

<script type="module">
import { initTabs } from "/js/tabs.mjs";
initTabs(document.querySelector('[aria-label="Benchmark results"]'));
const run = document.getElementById("bench-run");
const show = () => { for (const part of document.querySelectorAll("[data-run]")) part.hidden = part.dataset.run !== run.value; };
run.addEventListener("change", show);
window.addEventListener("pageshow", show);
</script>
