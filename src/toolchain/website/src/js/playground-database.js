// The playground's "SQLite database" example [WASM-BROWSER-COMPILER]: an Osprey program prints a schema, its rows,
// some queries and its own totals. This loads them into SQLite in the page, where the reader can query them.
const MARK = "::OSPREY-STUDIO|1";
// The SQL that works each of the program's totals out again from the rows.
const CHECKS = {
  total_revenue: "SELECT SUM(qty * price) FROM sales",
  total_units: "SELECT SUM(qty) FROM sales",
  order_count: "SELECT COUNT(*) FROM sales",
  premium_orders: "SELECT SUM(price >= 15) FROM sales",
};
const loaded = new Map();
let open = null; // one database at a time: the next run closes it

const notLoaded = (src) => new Error(`Could not load ${src}. Check your connection and press Run again.`);

export const isDatabase = (output) => output.split("\n").includes(MARK);

function loadScript(src) {
  if (!loaded.has(src)) {
    loaded.set(src, new Promise((resolve, reject) => {
      const script = Object.assign(document.createElement("script"), { src, onload: resolve });
      script.onerror = () => {
        loaded.delete(src);
        script.remove();
        reject(notLoaded(src));
      };
      document.head.append(script);
    }));
  }
  return loaded.get(src);
}

/** SQLite's own bytes. Its loader remembers a failed download for good, so it only ever gets bytes that arrived. */
async function sqliteBytes() {
  const src = "/assets/vendor/sqlite/sql-wasm.wasm";
  try {
    const response = await fetch(src);
    if (response.ok) return await response.arrayBuffer();
  } catch {
    // Refused below, like a download that the server answers with an error.
  }
  throw notLoaded(src);
}

async function loadSqlite() {
  await Promise.all([loadScript("/assets/vendor/sqlite/sql-wasm.js"), loadScript("/assets/vendor/prism/prism-core.min.js")]);
  await loadScript("/assets/vendor/prism/prism-sql.min.js");
  return window.initSqlJs({ wasmBinary: await sqliteBytes() });
}

/** The program's output, cut at its `::` lines. */
function parse(output) {
  const sections = [];
  for (const line of output.split("\n")) {
    if (line.startsWith("::")) sections.push({ name: line.slice(2).split("|"), lines: [] });
    else sections.at(-1)?.lines.push(line);
  }
  const text = (section) => section?.lines.join("\n").trim() ?? "";
  const named = (name) => sections.filter((section) => section.name[0] === name);
  return {
    schema: text(named("DDL")[0]),
    rows: text(named("SEED")[0]),
    queries: named("QUERY").map((section) => ({ label: section.name[2], sql: text(section) })),
    metrics: named("METRIC").map(({ name }) => [name[1], name[2]]),
  };
}

function make(tag, props = {}, ...children) {
  const { aria = {}, ...rest } = props;
  const el = Object.assign(document.createElement(tag), rest);
  for (const [key, value] of Object.entries(aria)) el.setAttribute(key, value);
  el.append(...children);
  return el;
}

function table(columns, rows) {
  const cell = (value) => make("td", { className: typeof value === "number" ? "num" : "" }, String(value ?? "null"));
  return make("table", {},
    make("thead", {}, make("tr", {}, ...columns.map((name) => make("th", { scope: "col" }, name)))),
    make("tbody", {}, ...rows.map((row) => make("tr", {}, ...row.map(cell)))));
}

/** Each total the program printed, beside what SQLite makes of the same rows. */
function totals(db, metrics) {
  const rows = metrics.map(([name, osprey]) => {
    if (!Object.hasOwn(CHECKS, name)) return [name.replaceAll("_", " "), osprey, "–"];
    try {
      return [name.replaceAll("_", " "), osprey, String(db.exec(CHECKS[name])[0].values[0][0])];
    } catch {
      return [name.replaceAll("_", " "), osprey, "–"];
    }
  });
  const differ = rows.filter(([, osprey, sqlite]) => sqlite !== "–" && sqlite !== osprey).length;
  return { rows, verdict: differ ? `${differ} differ. Rows you change here change only in SQLite.` : "SQLite gets the same totals." };
}

/** A text field for SQL over a coloured copy of its text. Cmd or Ctrl with Enter calls `run`. */
function sqlEditor(run) {
  const coloured = make("code", { className: "language-sql" });
  const layer = make("pre", { className: "language-sql", aria: { "aria-hidden": "true" } }, coloured);
  const sql = make("textarea", { id: "database-sql", spellcheck: false, autocapitalize: "off", aria: { "aria-label": "SQL query" } });
  const colour = () => { coloured.innerHTML = window.Prism.highlight(`${sql.value}\n`, window.Prism.languages.sql, "sql"); };
  sql.addEventListener("input", colour);
  sql.addEventListener("scroll", () => { layer.scrollTop = sql.scrollTop; layer.scrollLeft = sql.scrollLeft; });
  sql.addEventListener("keydown", (event) => { if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) { event.preventDefault(); run(); } });
  return { sql, box: make("div", { className: "database-editor" }, layer, sql), write: (text) => { sql.value = text; colour(); } };
}

/** Where a query's rows, what became of it and the totals appear. */
function results(db, metrics) {
  const status = make("p", { className: "database-status", aria: { role: "status" } });
  const result = make("div", { className: "database-table", tabIndex: 0, aria: { role: "region", "aria-label": "Query result" } });
  const compared = make("div", { className: "database-totals" });
  const say = (text, failed) => { status.textContent = text; status.classList.toggle("err", failed); };
  const show = (sets) => {
    const count = sets.at(-1)?.values.length ?? 0;
    result.replaceChildren(...sets.map(({ columns, values }) => table(columns, values)));
    say(sets.length ? `${count} row${count === 1 ? "" : "s"}` : `Done. ${db.getRowsModified()} changed.`, false);
    const { rows, verdict } = totals(db, metrics);
    compared.replaceChildren(make("h3", {}, "Osprey’s totals beside SQLite’s"), table(["total", "Osprey", "SQLite"], rows), make("p", {}, verdict));
  };
  const refuse = (error) => { result.replaceChildren(); say(error.message, true); };
  return { status, result, compared, show, refuse };
}

function build(db, { queries, metrics }) {
  const { status, result, compared, show, refuse } = results(db, metrics);
  const run = () => {
    try {
      show(db.exec(editor.sql.value));
    } catch (error) {
      refuse(error);
    }
  };
  const editor = sqlEditor(run);
  const pick = (sql) => { editor.write(sql); run(); };
  const buttons = queries.map(({ label, sql }) => make("button", { type: "button", onclick: () => pick(sql) }, label));
  const view = make("div", { className: "database" },
    make("div", { className: "database-queries", aria: { role: "group", "aria-label": "Queries" } }, ...buttons), editor.box,
    make("div", { className: "database-run" }, make("button", { type: "button", className: "primary", onclick: run }, "Run query"), status),
    result, compared);
  return { view, start: () => pick(queries[0]?.sql ?? "SELECT * FROM sqlite_schema;") };
}

/**
 * Shows the database that `output` describes inside `host`. When `signal` aborts before SQLite has loaded, the host is
 * left alone. SQL that SQLite refuses is shown in the view; only a failed download rejects.
 */
export async function mountDatabase(host, output, signal) {
  const SQL = await loadSqlite();
  if (signal?.aborted) return;
  open?.close();
  open = new SQL.Database();
  const program = parse(output);
  try {
    open.run(program.schema);
    open.run(program.rows);
  } catch (error) {
    host.replaceChildren(make("p", { className: "database-status err", aria: { role: "alert" } }, `SQLite refused the program’s rows: ${error.message}`));
    return;
  }
  const { view, start } = build(open, program);
  host.replaceChildren(view);
  start();
}
