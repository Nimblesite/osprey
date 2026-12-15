//! Compact, keyboard-operable reference navigation. Implements [DOC-EXPORT-HTML].
//!
//! A page carries one disclosure per group and its own entry, never the whole
//! tree: a tree on every page made an export grow with the square of its pages
//! (#494). `behavior.js` fills each group from the search index the page already
//! loads; without scripting a group links to its full list on the landing page.

use super::{render, Page, Site};
use std::fmt::Write as _;

/// One group of pages, as every sidebar names it.
pub(super) struct Group {
    name: String,
    count: usize,
}

pub(super) fn groups(pages: &[Page]) -> Vec<Group> {
    super::groups(pages)
        .into_iter()
        .map(|name| Group {
            name: name.to_owned(),
            count: pages.iter().filter(|page| page.group == name).count(),
        })
        .collect()
}

/// Where the landing page lists every member of `group`.
pub(super) fn anchor(group: &str) -> String {
    format!("group-{}", crate::docs::safe_slug(group))
}

fn disclosure(group: &Group, page: &Page, root: &str) -> String {
    let mut entries = format!(
        "<li><a href=\"{root}index.html#{}\">Browse all {}</a></li>",
        render::attr(&anchor(&group.name)),
        group.count
    );
    if page.group == group.name && page.slug != "index" {
        write!(
            entries,
            "<li><a href=\"{root}{slug}.html\" data-slug=\"{slug}\" aria-current=\"page\" title=\"{}\">{}</a></li>",
            render::attr(&page.title),
            render::text(&page.title),
            slug = render::attr(&page.slug),
        )
        .unwrap_or_default();
    }
    format!(
        "<details class=\"nav-group\" open data-group=\"{}\"><summary>{}<span class=\"nav-count\">{}</span></summary><ul class=\"nav\">{entries}</ul></details>",
        render::attr(&group.name),
        render::text(&super::group_label(&group.name)),
        group.count
    )
}

/// Brand and search stay in view while the reference tree scrolls independently.
pub(super) fn sidebar(site: &Site, page: &Page, root: &str) -> String {
    let nav: String = site
        .groups
        .iter()
        .map(|group| disclosure(group, page, root))
        .collect();
    format!(
        "<aside class=\"side\">\n\
<a class=\"brand\" href=\"{root}index.html\"><span class=\"brand-mark\" aria-hidden=\"true\">O</span><span><span class=\"brand-name\">Osprey</span><span class=\"brand-caption\">Documentation</span></span></a>\n\
<label class=\"skip\" for=\"q\">Search documentation</label>\n\
<div class=\"search-wrap\"><input id=\"q\" class=\"search\" type=\"search\" placeholder=\"Search documentation…\" autocomplete=\"off\" aria-keyshortcuts=\"/\"><kbd aria-hidden=\"true\">/</kbd></div>\n\
<div id=\"results\" role=\"region\" aria-label=\"Search results\" aria-live=\"polite\"></div>\n\
<details id=\"menu\" open><summary>Browse documentation</summary>\n\
<div id=\"tree\"><a class=\"overview-link\"{current} href=\"{root}index.html\">Overview</a>{nav}</div></details>\n\
<div class=\"side-footer\">Osprey API reference<span>Available offline</span></div>\n\
</aside>",
        current = if page.slug == "index" {
            " aria-current=\"page\""
        } else {
            ""
        },
    )
}
