// /wasm/ page — an Osprey wasm module seeds a browser SQLite database; the user
// adds rows and writes queries against it. SQL and Osprey are both highlighted
// with Prism using the SAME Osprey grammar the site build uses (eleventy.config.mjs).
import { runModule } from "/wasm/wasi-shim.mjs";
// The site-wide Osprey grammar, so this page colours exactly like every other
// Osprey snippet (eleventy.config.mjs highlights those with the same module).
import { ospreyGrammar as OSPREY_GRAMMAR } from "/js/osprey-grammar.mjs";

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));

const OSP_WASM = "/wasm/build/studio.osp.wasm";
const OSP_SRC = "/wasm/studio.osp";
const SQLJS = "/assets/vendor/sqlite/";
const PRISM = "/assets/vendor/prism/";

// Everything the page shows comes from the Osprey module's own output: the
// schema, the seed rows, the analytics queries and the metrics it computed.
const state = { SQL: null, db: null, ddl: "", seed: "", queries: [], metrics: {} };

// The SQL that recomputes each Osprey metric from the seeded table.
const CHECKS = {
  total_revenue: "SELECT SUM(qty * price) FROM sales",
  total_units: "SELECT SUM(qty) FROM sales",
  order_count: "SELECT COUNT(*) FROM sales",
  premium_orders: "SELECT SUM(price >= 15) FROM sales",
};

// Runtime libraries ship with the site so startup needs no third-party host.
function loadScript(src) {
  return new Promise((resolve, reject) => {
    if (document.querySelector(`script[src="${src}"]`)) return resolve();
    const s = document.createElement("script");
    s.src = src;
    s.onload = resolve;
    s.onerror = () => reject(new Error("could not load " + src));
    document.head.appendChild(s);
  });
}

async function initPrism() {
  await loadScript(PRISM + "prism-core.min.js");
  await loadScript(PRISM + "prism-sql.min.js");
  window.Prism.languages.osprey = OSPREY_GRAMMAR;
}

async function initSqlite() {
  await loadScript(SQLJS + "sql-wasm.js");
  return window.initSqlJs({ locateFile: (f) => SQLJS + f });
}

function hl(code, lang) {
  const P = window.Prism;
  return P && P.languages[lang] ? P.highlight(code, P.languages[lang], lang) : esc(code);
}

// ── run the Osprey wasm module, keep only the DDL + seed it emits ───────────
async function runOsprey() {
  const res = await fetch(OSP_WASM);
  if (!res.ok) throw new Error(`fetch ${OSP_WASM}: HTTP ${res.status}`);
  let text = "";
  await runModule(await res.arrayBuffer(), (t) => {
    text += t;
  });
  const grab = (start) => {
    const lines = [];
    let on = false;
    for (const line of text.split("\n")) {
      if (line === start) on = true;
      else if (line.startsWith("::")) on = false;
      else if (on) lines.push(line);
    }
    return lines.join("\n").trim();
  };
  state.ddl = grab("::DDL");
  state.seed = grab("::SEED");
  const lines = text.split("\n");
  state.queries = lines.flatMap((line, i) => {
    if (!line.startsWith("::QUERY|")) return [];
    const end = lines.findIndex((next, j) => j > i && next.startsWith("::"));
    return [{ label: line.split("|")[2], sql: lines.slice(i + 1, end).join("\n").trim() }];
  });
  state.metrics = Object.fromEntries(lines.filter((l) => l.startsWith("::METRIC|")).map((l) => l.split("|").slice(1)));
}

// Recompute each numeric metric in SQLite and report whether both engines agree.
function crossCheck() {
  return Object.entries(CHECKS).map(([name, sql]) => {
    const value = String(state.db.exec(sql)[0].values[0][0]);
    return { name, osprey: state.metrics[name], sqlite: value, agree: state.metrics[name] === value };
  });
}

function seedDb() {
  if (state.db) state.db.close();
  state.db = new state.SQL.Database();
  state.db.run(state.ddl);
  state.db.run(state.seed);
}

// ── rendering ───────────────────────────────────────────────────────────────
function tableHTML(result) {
  if (!result || !result.columns.length) return `<p class="muted">No rows.</p>`;
  const head = result.columns.map((c) => `<th>${esc(c)}</th>`).join("");
  const isNum = result.columns.map((_, i) => result.values.every((r) => typeof r[i] === "number"));
  const body = result.values
    .map((row) => "<tr>" + row.map((v, i) => `<td class="${isNum[i] ? "num" : ""}">${esc(v === null ? "null" : v)}</td>`).join("") + "</tr>")
    .join("");
  return `<table class="data"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>`;
}

function renderPresets() {
  $("presets").innerHTML = state.queries.map((p, i) => `<button class="preset" data-i="${i}">${esc(p.label)}</button>`).join("");
  $("presets")
    .querySelectorAll(".preset")
    .forEach((b) =>
      b.addEventListener("click", () => {
        $("sql").value = state.queries[Number(b.dataset.i)].sql;
        syncEditor();
        runQuery();
      })
    );
}

// Keep the highlight layer under the transparent textarea in sync.
function syncEditor() {
  $("sql-hl").innerHTML = hl($("sql").value, "sql");
  $("sql").parentElement.classList.add("hl-ready");
}

function runQuery() {
  const status = $("sql-status");
  const out = $("sql-result");
  const sql = $("sql").value.trim();
  if (!state.db || !sql) return;
  try {
    const t0 = performance.now();
    const result = state.db.exec(sql);
    const rows = result.length ? result[0].values.length : 0;
    out.innerHTML = result.length ? result.map(tableHTML).join("") : `<p class="muted">Statement ran — no result set.</p>`;
    out.hidden = false;
    status.className = "console-status ok";
    status.textContent = `${rows} row${rows === 1 ? "" : "s"} in ${(performance.now() - t0).toFixed(1)} ms`;
  } catch (err) {
    status.className = "console-status err";
    status.textContent = String(err.message || err);
  }
}

function nextId() {
  const r = state.db.exec("SELECT COALESCE(MAX(id), 0) + 1 FROM sales");
  return r.length ? r[0].values[0][0] : 1;
}

function addRow(event) {
  event.preventDefault();
  const status = $("add-status");
  const f = event.target;
  const product = f.product.value.trim();
  const region = f.region.value;
  const qty = Number(f.qty.value);
  const price = Number(f.price.value);
  if (!state.db || !product || qty < 1 || price < 1) return;
  try {
    state.db.run("INSERT INTO sales VALUES (?, ?, ?, ?, ?)", [nextId(), product, region, qty, price]);
    status.className = "add-status ok";
    status.textContent = `Added ${product} (${region}) — run a query to see it.`;
  } catch (err) {
    status.className = "add-status err";
    status.textContent = String(err.message || err);
  }
}

function setBanner(kind, html) {
  const b = $("banner");
  b.className = "banner" + (kind ? " " + kind : "");
  b.innerHTML = html;
}

// ── boot ─────────────────────────────────────────────────────────────────────
async function boot() {
  setBanner("", `<span class="spin"></span> Running the Osprey wasm module…`);
  try {
    await Promise.all([runOsprey(), initPrism()]);
  } catch (err) {
    setBanner("warn", `Could not run the Osprey module: <code>${esc(err.message || err)}</code>. Build assets with <code>make -C src/toolchain/website wasm-site</code>.`);
    return;
  }

  fetch(OSP_SRC)
    .then((r) => r.text())
    .then((src) => ($("src-code").innerHTML = hl(src, "osprey")))
    .catch(() => ($("src-code").textContent = "// could not load source"));

  renderPresets();
  $("sql").value = state.queries[0]?.sql ?? "SELECT * FROM sales;";
  syncEditor();

  setBanner("", `<span class="spin"></span> Loading SQLite (sql.js)…`);
  try {
    state.SQL = await initSqlite();
    seedDb();
    const checks = crossCheck();
    const agreed = checks.every((c) => c.agree);
    const m = state.metrics;
    setBanner(agreed ? "ok" : "warn", `Database ready. Osprey computed ${m.order_count} orders, ${m.total_units} units, revenue ${m.total_revenue} (${esc(m.revenue_tier ?? "")}), ${m.premium_orders} premium. ${agreed ? "SQLite recomputed all four and agrees." : `SQLite disagrees: ${checks.filter((c) => !c.agree).map((c) => `${c.name} ${c.osprey} vs ${c.sqlite}`).join(", ")}.`}`);
    runQuery();
  } catch (err) {
    setBanner("warn", `SQLite could not load: <code>${esc(err.message || err)}</code>.`);
  }
}

$("add-form").addEventListener("submit", addRow);
$("run-sql").addEventListener("click", runQuery);
$("reset-db").addEventListener("click", () => {
  seedDb();
  $("add-status").textContent = " ";
  const s = $("sql-status");
  s.className = "console-status ok";
  s.textContent = "database reset to Osprey seed";
});
const editor = $("sql");
editor.addEventListener("input", syncEditor);
editor.addEventListener("scroll", () => {
  const hlEl = $("sql-hl").parentElement;
  hlEl.scrollTop = editor.scrollTop;
  hlEl.scrollLeft = editor.scrollLeft;
});
editor.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key === "Enter") runQuery();
});

boot().catch((err) => setBanner("warn", `Unexpected error: <code>${esc(err.message || err)}</code>`));
