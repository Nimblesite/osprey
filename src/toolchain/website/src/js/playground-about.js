// What each example of the playground is and how to change it [WASM-BROWSER-COMPILER]. A mouse over an example's button, or
// the keyboard on it, shows its text under the buttons. A phone has no hover, so there About opens the open example's text.
const OPEN_MS = 200; // crossing other buttons on the way to the text does not change it
const CLOSE_MS = 250;

/** Shows the text of the example called `label`, which Clojure has in words of its own. */
function select({ about, isClojure }, label) {
  for (const text of about.children) {
    text.hidden = text.dataset.example !== label || (text.dataset.syntax === "clj") !== isClojure();
  }
}

/** Puts the text under the row of buttons, in line with `button` as far as there is room. */
function place(about, button) {
  const row = button.parentElement.parentElement;
  const furthest = row.clientWidth - about.offsetWidth - 8;
  about.style.top = `${row.offsetTop + row.offsetHeight + 2}px`;
  about.style.left = `${Math.max(8, Math.min(button.offsetLeft, furthest))}px`;
}

function putAway({ about, buttons }) {
  about.classList.remove("is-shown");
  for (const button of buttons.children) button.removeAttribute("aria-describedby");
}

function putUnder(page, button) {
  putAway(page);
  select(page, button.textContent);
  button.setAttribute("aria-describedby", page.about.id);
  page.about.classList.add("is-shown");
  place(page.about, button);
}

/** The text shown while a button is hovered or has the keyboard. */
function createTip(page) {
  let timer = 0;
  const keep = () => clearTimeout(timer);
  const hide = () => {
    keep();
    putAway(page);
  };
  const show = (button) => {
    keep();
    putUnder(page, button);
  };
  const later = (act, delay) => {
    keep();
    timer = setTimeout(act, delay);
  };
  return { keep, hide, show, showSoon: (button) => later(() => show(button), OPEN_MS), hideSoon: () => later(hide, CLOSE_MS) };
}

function followReader({ about, buttons }, tip) {
  buttons.addEventListener("pointerover", ({ target, pointerType }) => {
    if (pointerType === "mouse" && target.matches("button")) tip.showSoon(target);
  });
  buttons.addEventListener("focusin", ({ target }) => { if (target.matches(":focus-visible")) tip.show(target); });
  buttons.addEventListener("click", tip.hide);
  for (const event of ["pointerenter", "focusin"]) about.addEventListener(event, tip.keep);
  for (const part of [buttons, about]) {
    for (const event of ["pointerleave", "focusout"]) part.addEventListener(event, tip.hideSoon);
  }
  document.addEventListener("keydown", ({ key }) => { if (key === "Escape") tip.hide(); });
}

/** On a phone the text lies over the code, until the reader closes it. */
function open({ about, opener }, opened) {
  about.classList.toggle("is-open", opened);
  opener.setAttribute("aria-expanded", String(opened));
  opener.textContent = opened ? "Close" : "About";
}

/**
 * `page` has `about`, which holds a text for each example, the examples' `buttons`, the phone's About button `opener`, and
 * `isClojure`. Returns what to call when `label` is the open example, or null for the reader's own program.
 */
export function initAbout(page) {
  const tip = createTip(page);
  let current = null;
  followReader(page, tip);
  page.opener.addEventListener("click", () => {
    select(page, current);
    open(page, page.opener.getAttribute("aria-expanded") !== "true");
  });
  return (label) => {
    current = label;
    page.opener.disabled = !label;
    tip.hide();
    open(page, false);
  };
}
