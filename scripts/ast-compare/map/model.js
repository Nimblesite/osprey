// [AST-COMPARE-MAP] Indexes the generated map data and answers the questions the map asks of it:
// which concepts a feature holds, how Osprey serves a concept, and how many lines a node drags in.
"use strict";

const AST = (() => {
  const D = window.AST_MAP;
  const GROUPS = [
    { id: "native", title: "Osprey has a node", short: "node", mark: "=", on: true },
    { id: "lowered", title: "Osprey lowers it", short: "lowers", mark: "~", on: true },
    { id: "missing", title: "Osprey lacks it", short: "lacks", mark: "∅", on: false },
    { id: "plumbing", title: "Tree plumbing", short: "plumbing", mark: "·", on: false },
    { id: "tokens", title: "Tokens", short: "tokens", mark: "·", on: false },
  ];
  const SHORT = { typescript: "TS" };
  const langs = D.langs.map((l, i) => ({ ...l, slot: i + 1, short: SHORT[l.id] ?? l.title }));
  const nodes = D.nodes.map((n, i) => ({ ...n, id: `n${i}`, owner: n.n.split(".")[0], label: label(n) }));
  const byConcept = groupBy(nodes, (n) => n.c);
  const byLang = groupBy(nodes, (n) => n.l);
  const concepts = D.concepts.map((c) => ({ ...c, group: c.tag || c.status, nodes: byConcept.get(c.id) ?? [] }));
  const conceptById = new Map(concepts.map((c) => [c.id, c]));
  const features = D.features.map((f) => ({ ...f, concepts: concepts.filter((c) => c.f === f.id) }));
  const graphs = new Map(langs.map((l) => [l.id, graph(byLang.get(l.id) ?? [])]));

  function label(n) {
    const name = n.k === "variant" ? n.n.split(".")[1] : n.n;
    return n.l === "csharp" ? name.replace("Syntax", "") : name;
  }

  function groupBy(items, key) {
    const out = new Map();
    for (const item of items) out.set(key(item), [...(out.get(key(item)) ?? []), item]);
    return out;
  }

  // Per language: which units make up each declaration, and which units mention it.
  function graph(units) {
    const parts = groupBy(units, (u) => u.owner);
    const mentions = new Map();
    for (const u of units) {
      for (const name of u.r) {
        if (parts.has(name) && name !== u.owner) mentions.set(name, [...(mentions.get(name) ?? []), u]);
      }
    }
    const entries = units.filter((u) => u.k !== "variant" && !mentions.has(u.owner));
    return { parts, entries };
  }

  // Every unit reachable from `starts` without entering a unit in `blocked`.
  function reach(g, starts, blocked) {
    const seen = new Set();
    const queue = starts.filter((u) => !blocked.has(u));
    while (queue.length > 0) {
      const u = queue.pop();
      if (seen.has(u)) continue;
      seen.add(u);
      const next = [...(u.k === "variant" ? [] : g.parts.get(u.owner) ?? []), ...u.r.flatMap((name) => g.parts.get(name) ?? [])];
      for (const v of next) if (!blocked.has(v) && !seen.has(v)) queue.push(v);
    }
    return seen;
  }

  // The constellation of some units of one language: those units plus every unit the tree
  // reaches only through them. Removing the units would remove exactly these lines.
  function constellation(lang, units) {
    const g = graphs.get(lang);
    const mine = new Set(units);
    const below = reach(g, units, new Set());
    const kept = reach(g, g.entries, mine);
    return [...below].filter((u) => mine.has(u) || !kept.has(u));
  }

  const sum = (items, pick) => items.reduce((total, item) => total + pick(item), 0);
  const loc = (items) => sum(items, (n) => n.loc);

  // Nodes, lines and constellation lines of a set of concepts, per language.
  function tally(list) {
    const mine = list.flatMap((c) => c.nodes);
    return langs.map((l) => {
      const units = mine.filter((n) => n.l === l.id);
      return { lang: l, nodes: units.length, loc: loc(units), reach: loc(constellation(l.id, units)) };
    });
  }

  // Share of each language's lines that sit in each concept group.
  function coverage() {
    return langs.map((l) => {
      const units = byLang.get(l.id) ?? [];
      const cells = GROUPS.map((g) => loc(units.filter((n) => conceptById.get(n.c).group === g.id)));
      return { lang: l, total: loc(units), cells };
    });
  }

  function find(text) {
    const q = text.trim().toLowerCase();
    if (q.length < 2) return [];
    const hit = (s) => s.toLowerCase().includes(q);
    return [...concepts.filter((c) => hit(c.title)), ...nodes.filter((n) => hit(n.n))].slice(0, 40);
  }

  return { GROUPS, langs, nodes, concepts, conceptById, features, graphs, constellation, tally, coverage, find, loc, sum };
})();
