// Canvas 2D display-list host for @osprey/flutter `osprey_web` Wasm apps [FLUTTER-WASM-HOST].
// Renders batched display-list frames (`R`, `S`, `H`, `O`, `T`, `G`, `L`) onto a
// responsive high-DPI <canvas> inside #ferroui-host and dispatches pointer taps/drags
// back to the bounded guest app worker via `dispatch(requestPayload)`.

const DEFAULT_WIDTH = 420;
const DEFAULT_HEIGHT = 360;
const DRAG_SQ = 18 * 18;
const SHADOW_LIGHTS = [
  { fall: 0.0, spread: 0.19, sigma: 0.10, alpha: 0.028 },
  { fall: 0.98, spread: -0.18, sigma: 0.645, alpha: 0.246 },
];

function argbCss(argb, alphaScale = 1) {
  const u = argb >>> 0;
  const a = (((u >>> 24) & 255) / 255) * alphaScale;
  return `rgba(${(u >>> 16) & 255},${(u >>> 8) & 255},${u & 255},${a.toFixed(4)})`;
}

function rrectPath(ctx, x, y, w, h, tl, tr, br, bl) {
  const cap = Math.min(w * 0.5, h * 0.5);
  const radii = [tl, tr, br, bl].map((r) => Math.max(0, Math.min(r, cap)));
  ctx.beginPath();
  if (typeof ctx.roundRect === "function") {
    ctx.roundRect(x, y, w, h, radii);
    return;
  }
  const [r1, r2, r3, r4] = radii;
  ctx.moveTo(x + r1, y);
  ctx.lineTo(x + w - r2, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r2);
  ctx.lineTo(x + w, y + h - r3);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r3, y + h);
  ctx.lineTo(x + r4, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r4);
  ctx.lineTo(x, y + r1);
  ctx.quadraticCurveTo(x, y, x + r1, y);
  ctx.closePath();
}

function drawIcon(ctx, code, x, y, size, argb) {
  const s = size / 24;
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(s, s);
  ctx.strokeStyle = argbCss(argb);
  ctx.fillStyle = argbCss(argb);
  ctx.lineWidth = 2.2;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  if (code === 0xe047) {
    ctx.moveTo(12, 5);
    ctx.lineTo(12, 19);
    ctx.moveTo(5, 12);
    ctx.lineTo(19, 12);
    ctx.stroke();
  } else if (code === 0xe15f) {
    ctx.moveTo(9, 6);
    ctx.lineTo(15, 12);
    ctx.lineTo(9, 18);
    ctx.stroke();
  } else if (code === 0xe15e) {
    ctx.moveTo(15, 6);
    ctx.lineTo(9, 12);
    ctx.lineTo(15, 18);
    ctx.stroke();
  } else {
    ctx.arc(12, 12, 5, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

function drawShadow(ctx, x, y, w, h, radius, elevation, argb) {
  const pull = w > 1 && h > 1 && (radius === 0 || radius > 0.5) ? 0.5 : 0;
  for (const light of SHADOW_LIGHTS) {
    const blur = Math.max(0, (light.sigma * elevation - 0.5) / 0.288675);
    const spread = light.spread * elevation + pull;
    ctx.save();
    ctx.shadowColor = argbCss(argb, light.alpha);
    ctx.shadowBlur = blur * 2;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = light.fall * elevation;
    ctx.fillStyle = argbCss(argb, light.alpha);
    const sr = Math.max(0, radius - pull + spread);
    rrectPath(ctx, x + pull - spread, y + pull - spread, Math.max(0, w - 2 * pull + 2 * spread), Math.max(0, h - 2 * pull + 2 * spread), sr, sr, sr, sr);
    ctx.fill();
    ctx.restore();
  }
}

function drawGradient(ctx, p) {
  const x = +p[1], y = +p[2], w = +p[3], h = +p[4], r = +p[5];
  const stops = (p[10] || "").split(",").filter(Boolean);
  if (stops.length < 2) return;
  const grad = ctx.createLinearGradient(x + (+p[6] + 1) * w * 0.5, y + (+p[7] + 1) * h * 0.5, x + (+p[8] + 1) * w * 0.5, y + (+p[9] + 1) * h * 0.5);
  for (const stop of stops) {
    const [off, argb] = stop.split(":");
    grad.addColorStop(Math.max(0, Math.min(1, +off)), argbCss(+argb));
  }
  ctx.fillStyle = grad;
  rrectPath(ctx, x, y, w, h, r, r, r, r);
  ctx.fill();
}

function drawLayer(ctx, p) {
  const kind = +p[1], a = +p[2], b = +p[3], c = +p[4], d = +p[5];
  if (kind === 0) { ctx.restore(); return; }
  ctx.save();
  if (kind === 1) { ctx.beginPath(); ctx.rect(a, b, c, d); ctx.clip(); }
  else if (kind === 2) { rrectPath(ctx, a, b, c, d, +p[6], +p[7], +p[8], +p[9]); ctx.clip(); }
  else if (kind === 3) { ctx.globalAlpha *= Math.max(0, Math.min(1, a)); }
  else if (kind === 4) { ctx.transform(a, b, c, d, +p[6], +p[7]); }
  else if (kind === 5) { ctx.shadowOffsetX = a; ctx.shadowOffsetY = b; ctx.shadowBlur = c * 2; ctx.shadowColor = argbCss(+p[10]); }
  else if (kind === 6 && c > 0 && d > 0) { ctx.beginPath(); ctx.ellipse(a + c * 0.5, b + d * 0.5, c * 0.5, d * 0.5, 0, 0, Math.PI * 2); ctx.clip(); }
}

function paintOps(ctx, ops, width, height) {
  const texts = [];
  ctx.save();
  ctx.clearRect(0, 0, width, height);
  for (const line of ops) {
    const p = line.split("\t");
    const tag = p[0];
    if (tag === "R") {
      const r = +p[5];
      ctx.fillStyle = argbCss(+p[6]);
      rrectPath(ctx, +p[1], +p[2], +p[3], +p[4], r, r, r, r);
      ctx.fill();
    } else if (tag === "S") {
      const sw = +p[6], argb = +p[7];
      if (sw > 0 && ((argb >>> 24) & 255) > 0) {
        const r = Math.max(0, +p[5] - sw * 0.5);
        ctx.strokeStyle = argbCss(argb);
        ctx.lineWidth = sw;
        rrectPath(ctx, +p[1] + sw * 0.5, +p[2] + sw * 0.5, Math.max(0, +p[3] - sw), Math.max(0, +p[4] - sw), r, r, r, r);
        ctx.stroke();
      }
    } else if (tag === "H") {
      drawShadow(ctx, +p[1], +p[2], +p[3], +p[4], +p[5], +p[6], +p[7]);
    } else if (tag === "O") {
      ctx.fillStyle = argbCss(+p[4]);
      ctx.beginPath();
      ctx.arc(+p[1], +p[2], +p[3], 0, Math.PI * 2);
      ctx.fill();
    } else if (tag === "T") {
      const x = +p[1], y = +p[2], size = +p[3], argb = +p[4], code = +p[5], weight = +p[6], baseline = +p[8];
      const text = p.slice(10).join("\t");
      if (code !== 0) {
        drawIcon(ctx, code, x, y, size, argb);
      } else {
        ctx.font = `${weight > 0 ? weight : 400} ${size}px system-ui, -apple-system, sans-serif`;
        ctx.fillStyle = argbCss(argb);
        ctx.textBaseline = "alphabetic";
        ctx.fillText(text, x, y + baseline);
        if (text) texts.push(text);
      }
    } else if (tag === "G") {
      drawGradient(ctx, p);
    } else if (tag === "L") {
      drawLayer(ctx, p);
    }
  }
  ctx.restore();
  return texts;
}

export function createSceneHost({ hostElement, dispatch, onFrame }) {
  const rect = hostElement.getBoundingClientRect();
  const logicalW = Math.round(Math.max(340, Math.min(560, rect.width || DEFAULT_WIDTH)));
  const logicalH = Math.round(Math.max(300, Math.min(480, rect.height || DEFAULT_HEIGHT)));
  const canvas = document.createElement("canvas");
  canvas.id = "scene-canvas";
  canvas.width = logicalW;
  canvas.height = logicalH;
  canvas.style.width = `${logicalW}px`;
  canvas.style.height = `${logicalH}px`;
  canvas.dataset.logicalWidth = String(logicalW);
  canvas.dataset.logicalHeight = String(logicalH);
  canvas.tabIndex = 0;
  canvas.setAttribute("role", "application");
  canvas.setAttribute("aria-label", "Interactive Osprey WebAssembly UI canvas");
  const ctx = canvas.getContext("2d");

  let disposed = false;
  let rafId = 0;
  let frameCount = 0;
  let busy = false;
  let queued = null;

  function formatRequest(tapped, x, y, dx, dy, moving) {
    return [
      Math.round(logicalW * 1000),
      Math.round(logicalH * 1000),
      tapped ? 1 : 0,
      Math.round(x * 1000),
      Math.round(y * 1000),
      Math.round(performance.now()),
      Math.round(dx * 1000),
      Math.round(dy * 1000),
      moving ? 1 : 0,
    ].join("\t");
  }

  async function sendEvent(tapped, x, y, dx, dy, moving) {
    if (disposed) return;
    if (busy) {
      queued = [tapped, x, y, dx, dy, moving];
      return;
    }
    busy = true;
    try {
      await dispatch(formatRequest(tapped, x, y, dx, dy, moving));
    } finally {
      busy = false;
      if (queued && !disposed) {
        const next = queued;
        queued = null;
        void sendEvent(...next);
      }
    }
  }

  function renderFrame(ops, scheduled) {
    if (disposed) return;
    if (!canvas.isConnected) hostElement.replaceChildren(canvas);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (canvas.width !== Math.round(logicalW * dpr) || canvas.height !== Math.round(logicalH * dpr)) {
      canvas.width = Math.round(logicalW * dpr);
      canvas.height = Math.round(logicalH * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const texts = paintOps(ctx, ops, logicalW, logicalH);
    frameCount += 1;
    canvas.dataset.frameCount = String(frameCount);
    canvas.dataset.sceneText = texts.join(" | ");
    if (onFrame) onFrame({ frameCount, opCount: ops.length, texts });
    if (scheduled && !rafId) {
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        void sendEvent(false, 0, 0, 0, 0, false);
      });
    }
  }

  let down = false, dragged = false, startX = 0, startY = 0;
  const toLogical = (e) => {
    const r = canvas.getBoundingClientRect();
    return {
      x: ((e.clientX - r.left) / r.width) * logicalW,
      y: ((e.clientY - r.top) / r.height) * logicalH,
    };
  };
  canvas.addEventListener("pointerdown", (e) => {
    const pt = toLogical(e);
    startX = pt.x; startY = pt.y; down = true; dragged = false;
    if (typeof canvas.setPointerCapture === "function") canvas.setPointerCapture(e.pointerId);
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!down) return;
    const pt = toLogical(e);
    const dx = pt.x - startX, dy = pt.y - startY;
    dragged ||= dx * dx + dy * dy >= DRAG_SQ;
    if (dragged) void sendEvent(false, 0, 0, dx, dy, true);
  });
  canvas.addEventListener("pointerup", (e) => {
    if (!down) return;
    down = false;
    const pt = toLogical(e);
    const dx = pt.x - startX, dy = pt.y - startY;
    if (dragged) void sendEvent(false, 0, 0, dx, dy, false);
    else void sendEvent(true, pt.x, pt.y, 0, 0, false);
  });
  canvas.addEventListener("pointercancel", () => { down = false; });

  return {
    canvas,
    renderFrame,
    requestInitialFrame: () => sendEvent(false, 0, 0, 0, 0, false),
    dispose() {
      disposed = true;
      if (rafId) cancelAnimationFrame(rafId);
    },
  };
}
