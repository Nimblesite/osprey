---
layout: page.njk
wide: true
title: Benchmarks
description: Time and peak memory for Osprey, Rust, C, C#, Dart, TypeScript on Node.js, Codon, OCaml and Haskell on small programs, all timed in one run on one idle machine.
date: "git Last Modified"
tags: ["benchmarks", "performance"]
author: "Christian Findlay"
---

Small programs, written the same way in every language. Each must print the right answer before it is timed. ★ marks the programs where Osprey is fastest or lightest. [Method](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/README.md#methodology), [source](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/cases) and [raw data](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/results).

<div class="view-tabs" role="tablist" aria-label="Benchmark results">
<button type="button" id="tab-one-machine" role="tab" aria-controls="panel-one-machine" aria-selected="true" tabindex="0">One machine</button>
<button type="button" id="tab-every-run" role="tab" aria-controls="panel-every-run" aria-selected="false" tabindex="-1">Latest of each</button>
</div>

<div id="panel-one-machine" role="tabpanel" aria-labelledby="tab-one-machine">

Every language in one run, on one idle machine.

{% include "benchmarks-one-machine.html" %}

</div>

<div id="panel-every-run" role="tabpanel" aria-labelledby="tab-every-run" hidden>

The newest figure for each language. They come from different machines, so do not compare languages here.

{% include "benchmarks-tables.html" %}

</div>

<script type="module">
import { initTabs } from "/js/tabs.mjs";
initTabs(document.querySelector('[aria-label="Benchmark results"]'));
</script>
