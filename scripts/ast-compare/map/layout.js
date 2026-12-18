// [AST-COMPARE-MAP] Mind-map layout: every bubble is seeded on a ray leaving its parent, then
// springs along the tree and repulsion between bubbles settle the picture.
"use strict";

const Layout = (() => {
  const REST = { feature: 300, concept: 150, node: 66, more: 66, via: 66 };
  const LINE = 15;
  const spots = new Map();

  function outward(parent, index, count, spread) {
    const base = Math.atan2(parent.y, parent.x);
    const step = count > 1 ? spread / (count - 1) : 0;
    return parent.kind === "hub" ? (index / count) * Math.PI * 2 : base - spread / 2 + index * step;
  }

  // A bubble keeps its place between redraws; a new one starts on its parent's outward ray.
  function place(item, index, count) {
    const known = spots.get(item.id);
    if (known) return Object.assign(item, known);
    if (item.kind === "hub") return item;
    const parent = item.parent ?? { x: 0, y: 0, kind: "hub" };
    const angle = outward(parent, index, count, Math.min(5.2, 0.6 + count * 0.3));
    const reach = REST[item.kind] ?? 0;
    const spot = { x: parent.x + Math.cos(angle) * reach, y: parent.y + Math.sin(angle) * reach, vx: 0, vy: 0 };
    return Object.assign(item, spot, { home: item.kind === "feature" ? { x: spot.x, y: spot.y } : null });
  }

  function seed(items) {
    const kids = new Map();
    for (const item of items) kids.set(item.parent, [...(kids.get(item.parent) ?? []), item]);
    for (const item of items) {
      const family = kids.get(item.parent);
      place(item, family.indexOf(item), family.length);
    }
  }

  function spring(item, alpha) {
    const p = item.parent;
    const dx = item.x - p.x;
    const dy = item.y - p.y;
    const d = Math.hypot(dx, dy) || 1;
    const pull = ((d - (REST[item.kind] + item.r + p.r)) / d) * 0.12 * alpha;
    item.vx -= dx * pull;
    item.vy -= dy * pull;
    if (p.kind !== "hub") Object.assign(p, { vx: p.vx + dx * pull * 0.3, vy: p.vy + dy * pull * 0.3 });
  }

  function repel(a, b, alpha) {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const d = Math.hypot(dx, dy) || 1;
    const gap = a.r + b.r + (a.parent === b.parent ? 30 : 44);
    if (d > gap * 3) return;
    const push = ((d < gap ? 1.4 : 0.25) * gap * gap * alpha) / (d * d * 6);
    Object.assign(a, { vx: a.vx - (dx / d) * push, vy: a.vy - (dy / d) * push });
    Object.assign(b, { vx: b.vx + (dx / d) * push, vy: b.vy + (dy / d) * push });
    unstack(dx < 0 ? b : a, dx < 0 ? a : b, alpha);
  }

  // A label runs to the right of its bubble: two bubbles on one line of text move apart vertically.
  function unstack(left, right, alpha) {
    const dy = right.y - left.y;
    const reach = (left.x < 0 ? 0 : left.label.length * 6.2) + (right.x < 0 ? right.label.length * 6.2 : 0) + left.r + right.r + 8;
    if (Math.abs(dy) >= LINE || right.x - left.x > reach) return;
    const push = (LINE - Math.abs(dy)) * 0.5 * alpha * (dy < 0 ? -1 : 1);
    Object.assign(left, { vy: left.vy - push });
    Object.assign(right, { vy: right.vy + push });
  }

  // A feature is drawn back to its slot on the ring round the hub, so the ring stays even.
  function settle(item, alpha) {
    if (!item.home) return;
    Object.assign(item, { vx: item.vx + (item.home.x - item.x) * 0.2 * alpha, vy: item.vy + (item.home.y - item.y) * 0.2 * alpha });
  }

  function tick(items, alpha) {
    for (const item of items) if (item.parent) spring(item, alpha) || settle(item, alpha);
    for (let i = 0; i < items.length; i++) for (let j = i + 1; j < items.length; j++) repel(items[i], items[j], alpha);
    for (const item of items) {
      if (item.kind !== "hub") Object.assign(item, { x: item.x + item.vx, y: item.y + item.vy });
      Object.assign(item, { vx: item.vx * 0.6, vy: item.vy * 0.6 });
      spots.set(item.id, { x: item.x, y: item.y, vx: item.vx, vy: item.vy, home: item.home });
    }
  }

  return { seed, tick };
})();
