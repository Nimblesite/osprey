// [AST-COMPARE-MAP] Everything beside the map: the switches above it, the comparison tables on
// the left and the details of the selected bubble on the right.
"use strict";

(() => {
  const state = View.state;
  const esc = (text) => String(text).replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]);
  const pip = (lang) => `<span class="pip slot${lang.slot}"></span>${esc(lang.title)}`;
  const heat = (value, top) => `style="--heat:${top > 0 ? (value / top).toFixed(2) : 0}"`;
  const jump = (kind, id, text) => `<button class="jump" data-${kind}="${esc(id)}">${text}</button>`;
  const groupOf = (id) => AST.GROUPS.find((g) => g.id === id);
  const langOf = (id) => AST.langs.find((l) => l.id === id);

  function chip(kind, id, on, body) {
    return `<button class="chip" data-toggle="${kind}" data-id="${id}" aria-pressed="${on}">${body}</button>`;
  }

  function chips() {
    document.getElementById("langs").innerHTML = AST.langs.map((l) => chip("langs", l.id, state.langs.has(l.id), pip(l))).join("");
    document.getElementById("groups").innerHTML = AST.GROUPS.map((g) => {
      const count = AST.concepts.filter((c) => c.group === g.id).length;
      return chip("groups", g.id, state.groups.has(g.id), `<b>${g.mark}</b> ${esc(g.title)} <small>${count}</small>`);
    }).join("");
  }

  function coverage() {
    const rows = AST.coverage().map((row) => {
      const cells = row.cells.map((lines) => `<td ${heat(lines, row.total)}>${Math.round((100 * lines) / row.total)}%</td>`);
      return `<tr><th>${pip(row.lang)}</th><td>${row.total}</td>${cells.join("")}</tr>`;
    });
    const head = AST.GROUPS.map((g) => `<th title="${esc(g.title)}">${g.mark} ${esc(g.short)}</th>`).join("");
    return `<h2>Where each AST's lines go</h2><table class="grid"><tr><th>AST</th><th>lines</th>${head}</tr>${rows.join("")}</table>`;
  }

  function featureRows() {
    const tallies = AST.features.map((f) => ({ f, cells: AST.tally(f.concepts) }));
    const top = AST.langs.map((_, i) => Math.max(...tallies.map((t) => t.cells[i].loc)));
    return tallies.map(({ f, cells }) => {
      const tds = cells.map((c, i) => `<td ${heat(c.loc, top[i])} title="${c.nodes} nodes, ${c.loc} lines">${c.loc || ""}</td>`);
      return `<tr><th>${jump("feature", f.id, esc(f.title))}</th>${tds.join("")}</tr>`;
    });
  }

  function compare() {
    const head = AST.langs.map((l) => `<th title="${esc(l.title)}"><span class="pip slot${l.slot}"></span>${esc(l.short)}</th>`).join("");
    const features = `<h2>Lines per feature</h2><table class="grid"><tr><th>Feature</th>${head}</tr>${featureRows().join("")}</table>`;
    document.getElementById("compare").innerHTML = `${coverage()}${features}<p class="note">Lines are lines of each AST's typeDiagram model, so the five are counted the same way. Shading compares cells within a column.</p>`;
  }

  function tallyTable(concepts) {
    const rows = AST.tally(concepts).filter((t) => t.nodes > 0).map((t) => `<tr><th>${pip(t.lang)}</th><td>${t.nodes}</td><td>${t.loc}</td><td>${t.reach}</td></tr>`);
    return `<table class="grid"><tr><th>AST</th><th>nodes</th><th>lines</th><th title="These nodes plus every declaration the tree reaches only through them">constellation</th></tr>${rows.join("")}</table>`;
  }

  function foreign(concept) {
    return AST.loc(concept.nodes.filter((n) => n.l !== "osprey"));
  }

  function conceptLine(c) {
    return `<li>${jump("concept", c.id, `<b>${groupOf(c.status).mark}</b> ${esc(c.title)}`)} <small>${foreign(c)} lines elsewhere</small></li>`;
  }

  function overview() {
    const real = AST.concepts.filter((c) => !c.tag);
    const ranked = (status) => real.filter((c) => c.status === status).sort((a, b) => foreign(b) - foreign(a)).map(conceptLine).join("");
    const legend = AST.GROUPS.slice(0, 3).map((g) => `<li><b>${g.mark}</b> ${esc(g.title)}</li>`).join("");
    return `<h2>AST map</h2><p>Each ring shows how many lines of each language's AST a feature takes. Click a feature for its concepts, and a concept for the AST nodes behind it.</p>
      <ul class="plain">${legend}</ul>
      <h3>What Osprey gets without a node</h3><ul class="plain">${ranked("lowered")}</ul>
      <h3>What Osprey lacks</h3><ul class="plain">${ranked("missing")}</ul>`;
  }

  function featureDetails(f) {
    return `<h2>${esc(f.title)}</h2><p>${esc(f.about)}</p>${tallyTable(f.concepts)}<h3>Concepts</h3><ul class="plain">${f.concepts.map(conceptLine).join("")}</ul>`;
  }

  function verdict(c) {
    const via = c.via.map((name) => `<code>${esc(name)}</code>`).join(", ");
    const dead = c.dead.length > 0 ? ` Its AST still declares ${c.dead.map((n) => `<code>${esc(n)}</code>`).join(", ")}, which no source compiles to.` : "";
    if (c.status === "native") return `Osprey has a node for this.${via ? ` It also uses ${via}.` : ""}${dead}`;
    if (c.status === "lowered") return `Osprey has no node of its own for this: it compiles to ${via}.${dead}`;
    return "Osprey has no node for this.";
  }

  function probe(p) {
    const flavor = p.flavor === "default" ? "Osprey" : `${p.flavor} flavor`;
    const outcome = p.ok ? "accepted" : `rejected: ${esc(p.note)}`;
    return `<figure class="probe ${p.ok ? "ok" : "no"}"><figcaption>${p.ok ? "✓" : "✗"} ${esc(flavor)} ${outcome}</figcaption><pre>${esc(p.code)}</pre></figure>`;
  }

  function nodeLists(c) {
    return AST.langs.map((l) => {
      const mine = c.nodes.filter((n) => n.l === l.id).sort((a, b) => b.loc - a.loc);
      const items = mine.map((n) => `<li>${jump("node", n.id, esc(n.label))} <small>${n.loc}</small></li>`).join("");
      return mine.length > 0 ? `<h3>${pip(l)} <small>${mine.length} nodes, ${AST.loc(mine)} lines</small></h3><ul class="plain cols">${items}</ul>` : "";
    }).join("");
  }

  function conceptDetails(c) {
    const probes = c.probes.length > 0 ? `<h3>What the Osprey compiler does with it</h3>${c.probes.map(probe).join("")}` : "";
    return `<h2>${esc(c.title)}</h2><p class="verdict ${c.status}"><b>${groupOf(c.status).mark}</b> ${verdict(c)}</p>${tallyTable([c])}${probes}${nodeLists(c)}`;
  }

  function mentions(n) {
    const parts = AST.graphs.get(n.l).parts;
    const names = n.r.filter((name) => parts.has(name) && name !== n.owner);
    const items = names.map((name) => `<li>${jump("node", parts.get(name).find((u) => u.k !== "variant").id, esc(name))}</li>`).join("");
    return names.length > 0 ? `<h3>Mentions</h3><ul class="plain cols">${items}</ul>` : "";
  }

  function nodeDetails(n) {
    const c = AST.conceptById.get(n.c);
    const held = AST.constellation(n.l, [n]);
    const others = [...new Set(held.filter((u) => u !== n).map((u) => u.owner))];
    const alone = others.length > 0 ? `<p class="note">Only reachable through it: ${others.map(esc).join(", ")}.</p>` : "";
    return `<h2>${pip(langOf(n.l))} ${esc(n.n)}</h2><p><code>${esc(AST.langs.find((l) => l.id === n.l).model)}:${n.at}</code></p>
      <table class="grid"><tr><th>lines</th><th>fields</th><th>constellation</th></tr><tr><td>${n.loc}</td><td>${n.f}</td><td>${AST.loc(held)}</td></tr></table>${alone}
      <h3>Concept</h3><p>${jump("concept", c.id, esc(c.title))}</p><p class="verdict ${c.status}"><b>${groupOf(c.status).mark}</b> ${verdict(c)}</p>${mentions(n)}`;
  }

  function details(item) {
    const panel = document.getElementById("panel");
    if (!item || item.kind === "hub") panel.innerHTML = overview();
    else if (item.kind === "feature") panel.innerHTML = featureDetails(item.ref);
    else if (item.kind === "concept") panel.innerHTML = conceptDetails(item.ref);
    else if (item.kind === "more") panel.innerHTML = conceptDetails(item.parent.ref);
    else panel.innerHTML = nodeDetails(item.ref);
  }

  function results(text) {
    const found = AST.find(text);
    const items = found.map((x) => (x.nodes ? `<li>${jump("concept", x.id, esc(x.title))}</li>` : `<li>${jump("node", x.id, `${pip(langOf(x.l))} ${esc(x.n)}`)}</li>`));
    document.getElementById("panel").innerHTML = `<h2>Found ${found.length}</h2><ul class="plain">${items.join("")}</ul>`;
  }

  function toggle(button) {
    const set = state[button.dataset.toggle];
    set[set.has(button.dataset.id) ? "delete" : "add"](button.dataset.id);
    chips();
    View.draw();
  }

  function follow(data) {
    if (data.concept) View.reveal(AST.conceptById.get(data.concept));
    if (data.node) View.reveal(AST.nodes.find((n) => n.id === data.node));
    if (data.feature) View.openFeature(data.feature) || details({ kind: "feature", ref: AST.features.find((f) => f.id === data.feature) });
    chips();
  }

  function clicked(event) {
    const button = event.target.closest("button");
    if (!button) return;
    if (button.dataset.toggle) toggle(button);
    else if (button.id === "collapse") Object.assign(state, { features: new Set(), open: new Set(), full: new Set(), selected: null }) && (View.draw(), details(null));
    else if (button.id === "fit") View.fit();
    else follow(button.dataset);
  }

  state.onSelect = details;
  document.addEventListener("click", clicked);
  document.getElementById("search").addEventListener("input", (event) => (event.target.value.trim().length > 1 ? results(event.target.value) : details(null)));
  chips();
  compare();
  details(null);
  View.start();
})();
