// A draggable divider: it writes the first pane's share of `container` into the CSS variable --split.
// The panes sit side by side on a wide screen and stacked on a narrow one. Arrow keys move it too.
const MIN = 15;
const MAX = 85;
const STEP = 2;
const KEYS = { ArrowLeft: -STEP, ArrowUp: -STEP, ArrowRight: STEP, ArrowDown: STEP };

const shareOf = (splitter) => Number(splitter.getAttribute("aria-valuenow"));

function moveTo(splitter, container, percent) {
  const share = Math.min(MAX, Math.max(MIN, percent));
  container.style.setProperty("--split", `${share}%`);
  splitter.setAttribute("aria-valuenow", String(Math.round(share)));
}

/** Calls `onMove` with the share, in percent, that the reader drags or steps the divider to. */
function listen(splitter, container, narrow, onMove) {
  splitter.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    splitter.setPointerCapture(event.pointerId);
  });
  splitter.addEventListener("pointermove", (event) => {
    if (!splitter.hasPointerCapture(event.pointerId)) return;
    const box = container.getBoundingClientRect();
    onMove(100 * (narrow.matches ? (event.clientY - box.top) / box.height : (event.clientX - box.left) / box.width));
  });
  splitter.addEventListener("keydown", (event) => {
    if (!KEYS[event.key]) return;
    event.preventDefault();
    onMove(shareOf(splitter) + KEYS[event.key]);
  });
}

/** fit(height) gives a stacked second pane at least that many pixels; restore() undoes it, unless the reader moved it since. */
function roomFor(splitter, container, narrow) {
  let before = null;
  return {
    keep() { before = null; },
    fit(height) {
      const share = 100 * (1 - height / container.clientHeight);
      if (!narrow.matches || share >= shareOf(splitter)) return;
      before ??= shareOf(splitter);
      moveTo(splitter, container, share);
    },
    restore() {
      if (before !== null) moveTo(splitter, container, before);
      before = null;
    },
  };
}

export function initSplitter(splitter, container, narrowQuery) {
  const narrow = matchMedia(narrowQuery);
  const orient = () => splitter.setAttribute("aria-orientation", narrow.matches ? "horizontal" : "vertical");
  orient();
  narrow.addEventListener("change", orient);
  const room = roomFor(splitter, container, narrow);
  listen(splitter, container, narrow, (share) => {
    room.keep();
    moveTo(splitter, container, share);
  });
  return room;
}
