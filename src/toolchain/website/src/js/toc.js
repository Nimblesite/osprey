// [WEBSITE-PROSE-NAVIGATION] A single outline follows the article at every width.
(function () {
  const desktop = matchMedia("(min-width: 1025px)");
  const pages = document.querySelector(".docs-nav-desktop");
  const outline = document.querySelector(".prose-outline");
  const nav = outline.querySelector("nav");
  const heads = [...document.querySelectorAll(".prose :is(h2, h3)[id]")];

  // Scroll only the navigation column, never the document.
  function reveal(panel, link) {
    if (!panel?.clientHeight || !link) return;
    const top = link.getBoundingClientRect().top - panel.getBoundingClientRect().top;
    if (top >= 0 && top + link.offsetHeight <= panel.clientHeight) return;
    panel.scrollTop += top - panel.clientHeight / 3;
    if (panel.scrollTop <= 0) return;
    // Start on a whole entry, never a sliced one; the desktop tree's pinned section title covers the top.
    const pinned = panel === pages ? panel.querySelector(".docs-nav-section-title").offsetHeight : 0;
    const edge = panel.getBoundingClientRect().top + pinned;
    const entries = [...panel.querySelectorAll(pinned ? "a" : "a, .docs-nav-section-title")];
    const first = entries.findIndex(e => e.getBoundingClientRect().bottom > edge + 1);
    const move = i => entries[i].getBoundingClientRect().top - edge;
    const room = panel.scrollHeight - panel.clientHeight - panel.scrollTop;
    panel.scrollTop += pinned && first && move(first) > room ? move(first - 1) : move(first);
  }

  function resize() {
    outline.open = desktop.matches && !outline.hidden;
    reveal(pages, pages?.querySelector(".active"));
  }

  for (const panel of document.querySelectorAll(".toc-aside > details")) {
    panel.addEventListener("toggle", () => {
      if (panel.open) reveal(panel.querySelector("nav"), panel.querySelector(".active"));
    });
  }
  desktop.addEventListener("change", resize);
  outline.hidden = heads.length < 2;
  resize();
  if (outline.hidden) return;

  const list = document.createElement("ul");
  list.className = "toc-list";
  const links = heads.map(h => {
    const li = document.createElement("li");
    const a = document.createElement("a");
    li.className = "toc-" + h.tagName.toLowerCase();
    a.className = "toc-link";
    a.href = "#" + h.id;
    a.textContent = h.textContent.trim();
    li.append(a);
    list.append(li);
    return a;
  });
  nav.append(list);

  // A chosen heading near the end may never reach the reading line.
  let chosen, active;
  let pending = false;
  function spy() {
    pending = false;
    const line = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) + 24;
    const current = chosen || heads.findLast(h => h.getBoundingClientRect().top <= line) || heads[0];
    const next = links[heads.indexOf(current)];
    if (next === active) return;
    active?.classList.remove("active");
    active?.removeAttribute("aria-current");
    active = next;
    active.classList.add("active");
    active.setAttribute("aria-current", "location");
    if (desktop.matches) reveal(nav, active);
  }
  function queue() {
    if (!pending) requestAnimationFrame(spy);
    pending = true;
  }
  links.forEach((link, i) => link.addEventListener("click", () => {
    chosen = heads[i];
    if (!desktop.matches) outline.open = false;
    queue();
  }));
  for (const type of ["wheel", "touchmove", "keydown"]) addEventListener(type, () => { chosen = null; }, { passive: true });
  addEventListener("scroll", queue, { passive: true });
  spy();
})();
