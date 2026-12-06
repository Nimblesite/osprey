---
layout: page
permalink: /docs/releases/
title: Releases
description: Every published Osprey release, newest first, with links to its notes and downloads on GitHub.
tags:
- releases
- versions
---

Every published Osprey release, newest first, with the changes it shipped. Each version links to its notes and downloads. The full release history is also on [GitHub Releases](https://github.com/Nimblesite/osprey/releases).

{% if releases.list.length %}
{% for r in releases.list %}
## [{{ r.tag }}]({{ r.url }})

<p class="prose-meta">{{ r.date }}{% if loop.first %} · Latest{% endif %}{% if r.prerelease %} · Pre-release{% endif %}</p>

{% if r.changes.length %}
{% for c in r.changes -%}
- [{{ c.title }}]({{ c.url }})
{% endfor %}
{% else %}
See the [release notes]({{ r.url }}).
{% endif %}
{% endfor %}
{% else %}
The release list was unavailable when this page was built.
{% endif %}

To install the latest release, follow [Installing Osprey](/docs/installation/). [Feature status](/status/) describes what each part of the language supports today.
