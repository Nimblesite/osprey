import { initThemeToggle } from "/techdoc/js/theme-toggle.js";
import { initLanguageSwitcher } from "/techdoc/js/language-switcher.js";

const toggle = document.getElementById("mobile-menu-toggle");
const links = document.getElementById("site-navigation");
const mobile = window.matchMedia("(max-width: 900px)");
const isMenuOpen = () => toggle?.getAttribute("aria-expanded") === "true";

function setMenu(open, focus = false) {
  toggle.setAttribute("aria-expanded", String(open));
  toggle.setAttribute("aria-label", open ? "Close menu" : "Open menu");
  links.classList.toggle("open", open);
  document.body.classList.toggle("menu-open", open);
  if (focus) (open ? links.querySelector("a") : toggle)?.focus();
}

function dismissMenu(event) {
  if (event.key === "Escape" && isMenuOpen()) setMenu(false, true);
}

// Wide benchmark pages also have a docs menu, but no article outline script.
function initProseMenus() {
  const menus = document.querySelector(".toc-aside");
  if (!menus) return;
  const openPanel = () => menus.querySelector(':scope > details[open]');
  function close(event) {
    const panel = openPanel();
    if (!panel || !panel.querySelector("summary").getClientRects().length) return;
    if (event.type === "keydown") {
      if (event.key !== "Escape") return;
      panel.querySelector("summary").focus();
    } else if (menus.contains(event.target)) return;
    panel.open = false;
  }
  for (const type of ["keydown", "click", "focusin"]) document.addEventListener(type, close);
}

function initMobileMenu() {
  if (!toggle || !links) return;
  toggle.addEventListener("click", () => setMenu(!isMenuOpen(), !isMenuOpen()));
  document.addEventListener("keydown", dismissMenu);
  document.addEventListener("click", (event) => {
    if (!event.target.closest(".site-header") || event.target.closest("a.nav-link")) setMenu(false);
  });
  document.addEventListener("focusin", (event) => {
    if (!event.target.closest(".site-header")) setMenu(false);
  });
  mobile.addEventListener("change", () => setMenu(false));
  document.documentElement.classList.add("nav-ready");
}

initThemeToggle();
initLanguageSwitcher();
initMobileMenu();
initProseMenus();
