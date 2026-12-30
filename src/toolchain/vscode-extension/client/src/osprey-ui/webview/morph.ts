// Implements [UI-HOST-MORPH]: a told frame updates the live DOM in place instead of replacing it, so
// the node under the person's pointer, caret or selection survives every frame. Replacing the root's
// markup on each caret report destroyed the focused editor mid-drag, which made selection flicker.

type Field = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;

/** Whether a focused `field` keeps its draft over the value `framed` that the frame carries. */
export type Drafting = (field: Element, framed: string) => boolean;

export function syncAttributes(current: Element, next: Element): void {
  for (const attribute of Array.from(current.attributes)) {
    if (!next.hasAttribute(attribute.name))
      current.removeAttribute(attribute.name);
  }
  for (const attribute of Array.from(next.attributes)) {
    if (current.getAttribute(attribute.name) !== attribute.value)
      current.setAttribute(attribute.name, attribute.value);
  }
}

function isField(node: Node): node is Field {
  return (
    node instanceof HTMLInputElement ||
    node instanceof HTMLTextAreaElement ||
    node instanceof HTMLSelectElement
  );
}

/** A field takes the frame's value `framed` unless it holds a draft the frame has not seen yet, focused or
 * not: a click on Submit moves focus, and a frame answering an earlier event then wrote the old words back. */
function syncField(
  current: Field,
  next: Field,
  framed: string,
  drafting: Drafting,
): void {
  if (current instanceof HTMLInputElement && next instanceof HTMLInputElement)
    current.checked = next.checked;
  const kept = drafting(current, framed);
  if (current.value === framed || kept) return;
  const live =
    current === document.activeElement &&
    !(current instanceof HTMLSelectElement)
      ? current
      : null;
  const start = live?.selectionStart ?? null,
    end = live?.selectionEnd ?? null;
  current.value = framed;
  if (live !== null && start !== null && end !== null)
    live.setSelectionRange(start, end, live.selectionDirection ?? "none");
}

function sameKind(current: Node, next: Node): boolean {
  return (
    current.nodeType === next.nodeType && current.nodeName === next.nodeName
  );
}

function morphChildren(current: Node, next: Node, drafting: Drafting): void {
  const incoming = Array.from(next.childNodes);
  incoming.forEach((node, index) => {
    const live = current.childNodes[index];
    if (live === undefined) current.appendChild(node);
    else if (sameKind(live, node)) morphNode(live, node, drafting);
    else live.replaceWith(node);
  });
  while (current.childNodes.length > incoming.length)
    current.lastChild?.remove();
}

function morphNode(current: Node, next: Node, drafting: Drafting): void {
  if (!(current instanceof Element) || !(next instanceof Element)) {
    if (current.nodeValue !== next.nodeValue)
      current.nodeValue = next.nodeValue;
    return;
  }
  syncAttributes(current, next);
  // Read the frame's value first: morphing moves the frame's own child nodes into the live element,
  // which empties a textarea whose value is its text, so the draft was settled against "" and wiped.
  const framed = isField(next) ? next.value : null;
  morphChildren(current, next, drafting);
  if (isField(current) && isField(next) && framed !== null)
    syncField(current, next, framed, drafting);
}

/** Bring `root`'s children in line with `html`, keeping every node whose place and kind still match. */
export function morphFrame(
  root: HTMLElement,
  html: string,
  drafting: Drafting,
): void {
  const template = document.createElement("template");
  template.innerHTML = html;
  morphChildren(root, template.content, drafting);
}
