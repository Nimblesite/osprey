// [AST-COMPARE-MAP] Draws the map: a hub, a bubble per feature, a bubble per concept, and the AST
// nodes of an opened concept. Nothing below a concept is on screen until that concept is opened.
"use strict";

const View = (() => {
  const NS = "http://www.w3.org/2000/svg";
  const CAP = 8;
  const state = {
    langs: new Set(AST.langs.map((l) => l.id)),
    groups: new Set(AST.GROUPS.filter((g) => g.on).map((g) => g.id)),
    features: new Set(),
    open: new Set(),
    full: new Set(),
    selected: null,
    view: { x: 0, y: 0, k: 0.8 },
    alpha: 1,
    items: [],
    onSelect: () => {},
  };
  const svg = document.getElementById("map");
  const world = document.getElementById("world");

  const el = (name, attrs, text) => {
    const node = document.createElementNS(NS, name);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    if (text !== undefined) node.textContent = text;
    return node;
  };

  const shown = (nodes) => nodes.filter((n) => state.langs.has(n.l));
  const size = (base, lines, scale) => base + Math.sqrt(lines) * scale;

  // The slices of a bubble's ring: lines per language, for the languages switched on.
  function slices(nodes) {
    return AST.langs.filter((l) => state.langs.has(l.id)).map((l) => ({ lang: l, loc: AST.loc(nodes.filter((n) => n.l === l.id)) }));
  }

  function conceptItems(feature, parent) {
    const visible = feature.concepts.filter((c) => state.groups.has(c.group) && (shown(c.nodes).length > 0 || c.status !== "missing"));
    return visible.flatMap((c) => {
      const item = { id: `c:${c.id}`, kind: "concept", parent, ref: c, label: c.title, r: size(9, AST.loc(shown(c.nodes)), 0.55), slices: slices(c.nodes) };
      return [item, ...(state.open.has(c.id) ? nodeItems(c, item) : [])];
    });
  }

  function nodeItems(concept, parent) {
    const via = concept.via.map((name) => ({ id: `v:${concept.id}:${name}`, kind: "via", parent, ref: AST.nodes.find((n) => n.l === "osprey" && n.n === name), label: `via ${name}`, r: 7 }));
    const perLang = AST.langs.filter((l) => state.langs.has(l.id)).flatMap((l) => {
      const all = concept.nodes.filter((n) => n.l === l.id).sort((a, b) => b.loc - a.loc);
      const key = `${concept.id}:${l.id}`;
      const some = state.full.has(key) ? all : all.slice(0, CAP);
      const rest = all.length - some.length;
      const more = rest > 0 ? [{ id: `m:${key}`, kind: "more", parent, key, lang: l, label: `+${rest} ${l.title}`, r: 8 }] : [];
      return [...some.map((n) => ({ id: n.id, kind: "node", parent, ref: n, lang: l, label: n.label, r: size(4, n.loc, 1.1) })), ...more];
    });
    return [...via, ...perLang];
  }

  function scene() {
    const hub = { id: "hub", kind: "hub", parent: null, label: "", r: 26, x: 0, y: 0, vx: 0, vy: 0 };
    const features = AST.features.flatMap((f) => {
      const nodes = f.concepts.flatMap((c) => c.nodes);
      const item = { id: `f:${f.id}`, kind: "feature", parent: hub, ref: f, label: f.title, r: size(14, AST.loc(shown(nodes)), 0.6), slices: slices(nodes) };
      return [item, ...(state.features.has(f.id) ? conceptItems(f, item) : [])];
    });
    return [hub, ...features];
  }

  function ring(item) {
    const total = AST.sum(item.slices, (s) => s.loc);
    const round = 2 * Math.PI * item.r;
    let from = 0;
    return item.slices.filter((s) => s.loc > 0).map((s) => {
      const length = (s.loc / total) * round;
      const arc = el("circle", { r: item.r, class: `slice slot${s.lang.slot}`, "stroke-dasharray": `${Math.max(length - 2, 0.5)} ${round - Math.max(length - 2, 0.5)}`, "stroke-dashoffset": -from, transform: "rotate(-90)" });
      from += length;
      return arc;
    });
  }

  function mark(item) {
    if (item.kind === "hub") return "AST";
    if (item.kind !== "concept") return "";
    return AST.GROUPS.find((g) => g.id === item.ref.status).mark;
  }

  function tip(item) {
    if (item.kind === "node") return `${item.lang.title} ${item.ref.n}: ${item.ref.loc} lines`;
    if (item.kind === "more") return `Show the remaining ${item.lang.title} nodes`;
    if (item.kind === "via") return `Osprey carries this with ${item.ref.n}`;
    if (item.kind === "hub") return "Every feature of the five ASTs";
    return `${item.label}: ${item.slices.map((s) => `${s.lang.title} ${s.loc}`).join(", ")} lines`;
  }

  function bubble(item) {
    const lang = item.lang ? ` slot${item.lang.slot}` : "";
    const g = el("g", { class: `bubble ${item.kind}${lang}${state.selected === item.id ? " selected" : ""}`, tabindex: 0, role: "button" });
    g.append(el("title", {}, tip(item)), el("circle", { r: item.r, class: "body" }), ...(item.slices ? ring(item) : []));
    g.append(el("text", { class: "mark", dy: "0.35em" }, mark(item)), el("text", { class: "name", x: item.r + 5, dy: "0.35em" }, item.label));
    g.addEventListener("click", (event) => (event.stopPropagation(), pick(item)));
    g.addEventListener("keydown", (event) => event.key === "Enter" && pick(item));
    return Object.assign(item, { g });
  }

  function link(item) {
    return Object.assign(item, { line: el("line", { class: `link ${item.kind}` }) });
  }

  const flip = (set, id) => set[set.has(id) ? "delete" : "add"](id);

  function pick(item) {
    if (item.kind === "more") state.full.add(item.key);
    if (item.kind === "feature") flip(state.features, item.ref.id);
    if (item.kind === "concept") flip(state.open, item.ref.id);
    state.selected = item.id;
    state.onSelect(item);
    draw();
  }

  function draw() {
    state.items = scene();
    Layout.seed(state.items);
    state.items.forEach(bubble);
    document.getElementById("links").replaceChildren(...state.items.filter((i) => i.parent).map((i) => link(i).line));
    document.getElementById("nodes").replaceChildren(...state.items.map((i) => i.g));
    state.alpha = Math.max(state.alpha, 0.7);
    requestAnimationFrame(frame);
  }

  function paint() {
    world.setAttribute("transform", `translate(${svg.clientWidth / 2 + state.view.x} ${svg.clientHeight / 2 + state.view.y}) scale(${state.view.k})`);
    for (const item of state.items) {
      item.g.setAttribute("transform", `translate(${item.x} ${item.y})`);
      item.g.classList.toggle("west", item.x < 0);
      item.g.lastChild.setAttribute("x", item.x < 0 ? -item.r - 5 : item.r + 5);
      if (item.line) for (const [key, value] of Object.entries({ x1: item.parent.x, y1: item.parent.y, x2: item.x, y2: item.y })) item.line.setAttribute(key, value);
    }
  }

  function frame() {
    if (state.alpha > 0.02) {
      Layout.tick(state.items, state.alpha);
      state.alpha *= 0.97;
      requestAnimationFrame(frame);
    }
    paint();
  }

  // Opens whatever hides `target` (a concept or a node) and selects it.
  function reveal(target) {
    const concept = target.nodes ? target : AST.conceptById.get(target.c);
    state.groups.add(concept.group);
    state.features.add(concept.f);
    if (!target.nodes) Object.assign(state, { langs: state.langs.add(target.l) }) && state.full.add(`${concept.id}:${target.l}`);
    state.open.add(concept.id);
    state.selected = target.nodes ? `c:${concept.id}` : target.id;
    draw();
    state.onSelect(state.items.find((i) => i.id === state.selected));
  }

  function zoom(event) {
    event.preventDefault();
    const k = Math.min(3, Math.max(0.2, state.view.k * (event.deltaY < 0 ? 1.1 : 0.9)));
    const px = event.offsetX - svg.clientWidth / 2;
    const py = event.offsetY - svg.clientHeight / 2;
    const ratio = k / state.view.k;
    state.view = { x: px - (px - state.view.x) * ratio, y: py - (py - state.view.y) * ratio, k };
    paint();
  }

  function pan(event) {
    if (event.buttons !== 1) return;
    state.view = { ...state.view, x: state.view.x + event.movementX, y: state.view.y + event.movementY };
    paint();
  }

  // Scales and centres the view so every bubble and its label is on screen.
  function fit() {
    const xs = state.items.flatMap((i) => [i.x - i.r - (i.x < 0 ? i.label.length * 7 : 0), i.x + i.r + (i.x < 0 ? 0 : i.label.length * 7)]);
    const ys = state.items.flatMap((i) => [i.y - i.r, i.y + i.r]);
    const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const k = Math.min(1.4, (svg.clientWidth - 40) / (right - left), (svg.clientHeight - 40) / (bottom - top));
    state.view = { x: (-(left + right) / 2) * k, y: (-(top + bottom) / 2) * k, k };
    paint();
  }

  function openFeature(id) {
    state.features.add(id);
    state.selected = `f:${id}`;
    draw();
  }

  // `#control,while,missing,rust:ExprKind.While` opens those features, concepts and nodes and
  // switches those groups on.
  function fromHash() {
    for (const id of decodeURIComponent(location.hash.slice(1)).split(",")) {
      if (AST.features.some((f) => f.id === id)) state.features.add(id);
      if (AST.GROUPS.some((g) => g.id === id)) state.groups.add(id);
      if (AST.conceptById.has(id)) reveal(AST.conceptById.get(id));
      const node = AST.nodes.find((n) => `${n.l}:${n.n}` === id);
      if (node) reveal(node);
    }
  }

  function start() {
    svg.addEventListener("wheel", zoom, { passive: false });
    svg.addEventListener("pointermove", pan);
    window.addEventListener("resize", paint);
    fromHash();
    draw();
    for (let i = 0; i < 300; i++) Layout.tick(state.items, 0.6);
    fit();
  }

  return { state, start, draw, reveal, fit, openFeature };
})();
