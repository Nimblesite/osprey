---
layout: page.njk
wide: true
title: Benchmarks
description: Time and peak memory for Osprey, Rust, C, C#, Dart, TypeScript on Node.js, Codon, Blood, Rattle, OCaml and Haskell on small programs, by machine, with the OS, every language version and the Osprey commit.
date: "git Last Modified"
tags: ["benchmarks", "performance"]
author: "Christian Findlay"
---

{% include "benchmarks-tables.html" %}

<script type="module">
import { initTabs } from "/js/tabs.mjs";
initTabs(document.querySelector('[aria-label="Benchmark results"]'));
const machine = document.getElementById("bench-machine");
const show = () => { for (const part of document.querySelectorAll("[data-machine]")) part.hidden = part.dataset.machine !== machine.value; };
machine.addEventListener("change", show);
window.addEventListener("pageshow", show);
</script>
