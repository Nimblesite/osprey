// A draggable divider between two panes side by side: it writes the first one's share of `container` into the CSS
// variable --split. Arrow keys move it too.
const MIN = 15;
const MAX = 85;
const STEP = 2;
const KEYS = { ArrowLeft: -STEP, ArrowRight: STEP };

const shareOf = (splitter) => Number(splitter.getAttribute("aria-valuenow"));

function moveTo(splitter, container, percent) {
  const share = Math.min(MAX, Math.max(MIN, percent));
  container.style.setProperty("--split", `${share}%`);
  splitter.setAttribute("aria-valuenow", String(Math.round(share)));
}

export function initSplitter(splitter, container) {
  splitter.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    splitter.setPointerCapture(event.pointerId);
  });
  splitter.addEventListener("pointermove", (event) => {
    if (!splitter.hasPointerCapture(event.pointerId)) return;
    const box = container.getBoundingClientRect();
    moveTo(splitter, container, 100 * ((event.clientX - box.left) / box.width));
  });
  splitter.addEventListener("keydown", (event) => {
    if (!KEYS[event.key]) return;
    event.preventDefault();
    moveTo(splitter, container, shareOf(splitter) + KEYS[event.key]);
  });
}
