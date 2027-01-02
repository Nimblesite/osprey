function navigate(event, tabs, select) {
  const shown = tabs.filter((tab) => tab.offsetParent !== null);
  const index = shown.indexOf(event.target);
  const next = { ArrowRight: index + 1, ArrowLeft: index - 1, Home: 0, End: shown.length - 1 }[event.key];
  if (index < 0 || next === undefined) return;
  event.preventDefault();
  select(shown.at(next % shown.length).id, true);
}

// Tabs for a [role=tablist]: each tab names its panel with aria-controls. Click,
// arrow keys, Home and End move between them. Returns select(tabId, moveFocus).
export function initTabs(list) {
  const tabs = [...list.querySelectorAll('[role="tab"]')];
  function select(tabId, moveFocus = false) {
    for (const tab of tabs) {
      const active = tab.id === tabId;
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
      document.getElementById(tab.getAttribute("aria-controls")).hidden = !active;
      if (active && moveFocus) tab.focus();
    }
  }
  list.addEventListener("click", (event) => {
    const tab = event.target.closest('[role="tab"]');
    if (tab) select(tab.id);
  });
  list.addEventListener("keydown", (event) => navigate(event, tabs, select));
  return select;
}
