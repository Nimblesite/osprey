// [ISSUE-GRAPH-THEME] The /docs/issue-graph/ page: a hover card and a details panel for each
// issue, read from the embedded graph.json. The SVG stays presentation only; without this
// script every issue is still a link to GitHub.
(function () {
  const svg = document.querySelector("svg.ig");
  const source = document.getElementById("ig-data");
  const panel = document.getElementById("ig-panel");
  const card = document.getElementById("ig-card");
  if (!svg || !source || !panel || !card) return;
  // Out of the article, so prose typography stays off the card and the panel.
  document.body.append(card, panel);

  const graph = JSON.parse(source.textContent);
  const issues = new Map(graph.issues.map((issue) => [issue.number, issue]));
  const groups = new Map(graph.groups.map((group) => [group.id, group.name]));
  const priorities = new Map(graph.priorities.map((p) => [p.id, p.name]));
  const links = [...svg.querySelectorAll(".ig-link")];
  const node = (number) => svg.querySelector(`#ig-n${number}`);
  let selected = null;

  const RELATIONS = [
    ["blocks", "source", "Blocks"], ["blocks", "target", "Blocked by"],
    ["sub_issue", "source", "Sub-issues"], ["sub_issue", "target", "Part of"],
    ["reference", "source", "Mentions"], ["reference", "target", "Mentioned by"],
  ];

  // The issues on the far end of each relationship kind, from this issue's side.
  function relations(number) {
    return RELATIONS.map(([kind, side, title]) => {
      const other = side === "source" ? "target" : "source";
      const found = graph.edges.filter((e) => e.kind === kind && e[side] === number).map((e) => e[other]);
      return { kind, title, numbers: found.filter((n) => issues.has(n)) };
    }).filter((r) => r.numbers.length);
  }

  function neighbours(number) {
    return new Set([number, ...relations(number).flatMap((r) => r.numbers)]);
  }

  function light(number) {
    const near = neighbours(number);
    svg.classList.add("ig-focus");
    svg.querySelectorAll(".ig-node").forEach((n) => n.classList.toggle("is-near", near.has(Number(n.dataset.number))));
    links.forEach((l) => l.classList.toggle("is-lit",
      Number(l.dataset.source) === number || Number(l.dataset.target) === number));
  }

  function unlight() {
    if (selected) return light(selected);
    svg.classList.remove("ig-focus");
    svg.querySelectorAll(".is-near, .is-lit").forEach((e) => e.classList.remove("is-near", "is-lit"));
  }

  function el(tag, className, text) {
    const e = document.createElement(tag);
    if (className) e.className = className;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  function chips(issue) {
    const row = el("p", "ig-chips");
    row.append(el("span", "ig-chip ig-chip--group", groups.get(issue.group) ?? issue.group));
    if (issue.priority !== "normal") row.append(el("span", "ig-chip ig-chip--priority", priorities.get(issue.priority) ?? issue.priority));
    // The group and priority already have chips, whether they came from a plain or a prefixed label.
    const shown = (name) => [issue.group, issue.priority].includes(name.toLowerCase().split("/").pop());
    issue.labels.filter((l) => !shown(l.name)).forEach((l) => row.append(el("span", "ig-chip", l.name)));
    return row;
  }

  function showCard(number) {
    const issue = issues.get(number);
    const box = node(number).getBoundingClientRect();
    const count = relations(number).reduce((sum, r) => sum + r.numbers.length, 0);
    card.replaceChildren(el("p", "ig-card-meta", `#${number} · ${groups.get(issue.group) ?? issue.group}`),
      el("p", "ig-card-title", issue.title),
      el("p", "ig-card-hint", `${count ? `${count} related · ` : ""}select for details`));
    card.hidden = false;
    // Beside the issue, never over it or its neighbours above and below.
    const width = card.offsetWidth;
    const right = box.right + 14;
    card.style.left = `${right + width < innerWidth - 8 ? right : Math.max(8, box.left - 14 - width)}px`;
    card.style.top = `${Math.min(Math.max(8, box.top + box.height / 2 - card.offsetHeight / 2), innerHeight - card.offsetHeight - 8)}px`;
  }

  function relationList(r) {
    const section = el("section", "ig-relations");
    section.append(el("h3", `ig-relations-title ig-relations-title--${r.kind}`, `${r.title} · ${r.numbers.length}`));
    const list = el("ul");
    r.numbers.forEach((n) => {
      const item = el("li");
      const button = el("button", "ig-related");
      button.type = "button";
      button.append(el("span", "ig-related-number", `#${n}`), el("span", "ig-related-title", issues.get(n).title));
      button.addEventListener("click", () => select(n, true));
      item.append(button);
      list.append(item);
    });
    section.append(list);
    return section;
  }

  // A GitHub user as avatar and @login, linked to their profile.
  function person(p) {
    const link = el("a", "ig-person");
    link.href = `https://github.com/${encodeURIComponent(p.login)}`;
    link.target = "_blank";
    link.rel = "noopener";
    if (p.avatar) {
      const img = el("img", "ig-avatar");
      img.src = `${p.avatar}${p.avatar.includes("?") ? "&" : "?"}s=48`;
      img.alt = "";
      img.width = img.height = 24;
      img.loading = "lazy";
      link.append(img);
    }
    link.append(`@${p.login}`);
    return link;
  }

  function people(issue) {
    const day = (iso) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
    const by = el("p", "ig-panel-people");
    if (issue.author.login) by.append("Opened by ", person(issue.author), " · ");
    by.append(`${day(issue.created_at)} · updated ${day(issue.updated_at)}`);
    if (issue.assignees.length) {
      by.append(el("br"), "Assigned to ");
      issue.assignees.forEach((a, i) => by.append(...(i ? [", "] : []), person(a)));
    }
    return by;
  }

  function render(issue) {
    const body = panel.querySelector(".ig-panel-body");
    const open = el("a", "ig-panel-link", "Open on GitHub ↗");
    open.href = issue.url;
    open.target = "_blank";
    open.rel = "noopener";
    body.replaceChildren(el("p", "ig-panel-number", `#${issue.number}`), chips(issue),
      el("h2", "ig-panel-title", issue.title), people(issue),
      ...(issue.excerpt ? [el("p", "ig-panel-excerpt", issue.excerpt.replace(/\*\*|__|`/g, ""))] : []),
      ...relations(issue.number).map(relationList), open);
    body.scrollTop = 0;
  }

  function select(number, focus) {
    svg.querySelector(".is-selected")?.classList.remove("is-selected");
    selected = number;
    node(number).classList.add("is-selected");
    render(issues.get(number));
    panel.hidden = false;
    card.hidden = true;
    light(number);
    if (focus) node(number).scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    panel.querySelector(".ig-panel-close").focus({ preventScroll: true });
  }

  function close() {
    const last = selected;
    svg.querySelector(".is-selected")?.classList.remove("is-selected");
    selected = null;
    panel.hidden = true;
    unlight();
    if (last) node(last).focus({ preventScroll: true });
  }

  svg.querySelectorAll(".ig-node").forEach((n) => {
    const number = Number(n.id.slice(4));
    const title = n.querySelector("title");
    n.dataset.number = number;
    n.setAttribute("aria-label", title?.textContent ?? `Issue ${number}`);
    title?.remove();
    n.addEventListener("pointerenter", (e) => { if (e.pointerType === "mouse") { light(number); showCard(number); } });
    n.addEventListener("pointerleave", () => { card.hidden = true; unlight(); });
    n.addEventListener("focus", () => { light(number); showCard(number); });
    n.addEventListener("blur", () => { card.hidden = true; unlight(); });
    n.addEventListener("click", (e) => { e.preventDefault(); select(number, false); });
  });

  panel.querySelector(".ig-panel-close").addEventListener("click", close);
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && selected) close(); });
  svg.addEventListener("click", (e) => { if (selected && !e.target.closest(".ig-node")) close(); });
})();
