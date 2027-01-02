# Documentation tools

The corresponding DocumentationComments contract is [here](../language/0026-DocumentationComments.md).

## Example extraction `[DOC-DOCTEST-HARNESS]`

Inside a recognized examples section, each fenced block with an
[example label](#flavors-of-an-example-doc-example-flavors) becomes a `DocExample`. The next
fence labeled `output`, separated from the example by nothing but blank lines,
supplies `expected_output` and sets `run` to `true`; without one,
`expected_output` is absent and `run` is `false`.

An `output` fence that no example precedes — one after an unlabelled fence, or
after prose — compares nothing. It is recorded as a problem with the
documentation rather than dropped, and `--doctests` fails on it, naming the
declaration: an expected output that is never checked must not read as a pass.

`osprey <file-or-project> --doctests` validates the original sources, then checks
each example independently, in the flavor its label names or else the owning
file's. A project may contain every flavor and does not need an application entry for documentation.
The example has access to the documented declaration's lexical scope, including
private module helpers. Application entry statements and `main` are not run
automatically; an example may call a documented `main` explicitly.
Bindings from one example never become visible to another.

`OSPREY_TEST_JOBS` accepts a positive integer and limits the CLI's doctest
workers. The corpus runs its files and projects one at a time, each with that
many doctest workers. `OSPREY_DOCTEST_SHARD=part/parts` runs every
`parts`-th documented declaration from the `part`-th, so CI splits the examples
of every file and project over jobs that each fit their timeout.

Every example is type-checked, including declarations it does not call. An
example without an output fence is compile-only. A runnable example compiles
through the ordinary native or `wasm32` backend, must exit successfully, and
must produce the exact bytes in the output fence plus its final newline. An
empty output fence expects no stdout bytes. Spaces and blank lines are
significant. A failure names the source, declaration, and example ordinal;
the command exits unsuccessfully if any example fails or any examples section
holds an orphaned `output` fence.

Add ` native` to an example's label, as in `osprey native`, when it requires an operation
unavailable in WebAssembly. Native runs check stdout as usual. WebAssembly
runs still type-check the example and require the target capability check to
reject it. If the example becomes portable, the harness fails so its fence can
run on both targets.

### Flavors of an example `[DOC-EXAMPLE-FLAVORS]`

A label picks the flavor its example is written in, whatever the flavor of the
file that documents it:

| Label | Flavor |
| --- | --- |
| `osprey` | the documenting file's |
| `osprey-default` | Default |
| `osprey-ml`, `ospml` | ML |
| `osprey-python` | Python |
| `osprey-typescript` | TypeScript |
| `osprey-dart` | Dart |

A fence with another label, or with none, is no example.

Example fences that follow one another with nothing but blank lines between
them, each naming a flavor that no other one of them names, are twins: one
example, written in several flavors. The `output` fence after the last belongs to
all of them, so each must print exactly that. A twin that does not fails under
its own ordinal, and the failure names its fence and the fences beside it. An
`output` fence between two examples ends the first, and an `osprey` fence is
nobody's twin. Generated documentation shows twins in order, each under its own
label, and their output once.

An example that declares `main` runs it, and the example fails when `main`
answers a status other than 0 or, in Dart, throws an exception that nothing
catches.

The tests are `osprey-cli/tests/cases/example_flavors.rs`, which runs every
flavor's example in a file of every flavor, and the tests in
`osprey-syntax/src/docparse/examples.rs`.

### Wrapper names `[DOC-DOCTEST-WRAPPER-DEPTH]`

The harness wraps each example in one generated function per enclosing namespace
or module, and the wrapper at depth *n* has its own name,
`$documentation_example<n>` (`doctests/synthesize.rs`, `runner`). The same name
never appears twice in one namespace, wherever a project's `default_namespace`
places the outermost wrapper, so a package whose default namespace is its own
runs its examples at namespace and module depth in every flavor.

Native examples default to `gc` and support `--memory=gc|arc|ownership`. ARC and ownership execution each
require exactly one zero-live-object exit sentinel. `wasm32` defaults to ARC, rejects tracing GC, and uses `OSPREY_WASM_RUN` (default `wasmtime`) as its executable host.
Each runnable example has a 30-second execution limit, configurable through a
positive `OSPREY_DOCTEST_TIMEOUT_MS`. Compilation is outside this execution limit.

The existing corpus harness runs documentation examples in its native allocator
passes and its WASM pass. It visits every file holding an example fence under any
accepted label or an `output` fence, rejects malformed result summaries and output
drift. It also runs, as a project, every package under `src/osprey/packages/`
whose sources hold such a fence, and requires at least 28 successful examples in
all (`corpus_doctests.sh`).

## Markdown rendering `[DOC-EXPORT]`

`DocComment::render_markdown` emits the summary, body, and populated structured
sections in model order. LSP declaration hovers append this rendering beneath
the declaration signature or type ([LSP-HOVER-DOCS]). Authorship is rendered
after the version section when present.

`osprey --docs --docs-dir <directory>` exports the built-in reference. Supply
`--source <file-or-project>` or a positional source to include user APIs. The
exporter validates syntax, module contracts, and types before writing pages.
Files inherit the same flavor selection as compilation; projects select the
flavor per source. Library projects do not need an application entry.

User pages include file and namespace documentation, module documentation,
public functions and values, types, effects and their operations, externs, and
module signatures. Public declarations appear even without comments. Module
visibility is the compiler's finalized surface, including signature ascription;
private members and opaque type representations are excluded. Public type pages
show their representation, fields and variants. Function signatures come from
the editor's inferred signature and retain generic binders and the declared
effect row. The exporter replaces the editor's resolved row with the author's
source-local row once. ML source signatures and example fences are
presented in the ML flavor.

Function pages also include the same inferred effect requirements as editor hover ([LSP-EFFECT-REQUIREMENTS](0020-LanguageServerAndEditors.md#inferred-effect-requirements-lsp-effect-requirements)). This includes transitive required operations, separate host runtime operations and explicit unresolved-callback status. It is distinct from a written upper bound and from the source operations listed elsewhere on the page. Only the compiler's summary supplies these facts; the documentation exporter must not infer a second answer by walking source calls.

A declaration with no comment still states facts about itself, and its page
carries them: the effects it performs, each linked to the effect's own page; the
result type where one was written; and the file and line it is declared on. An
ML page also lists the parameter names, which a curried signature line does not
carry — the names are read through the lambda chain currying lowers a clause
head into, so a three-argument function lists three arguments. A Default
signature line already names every parameter, so no list repeats it. A section
the author wrote themselves is never duplicated by a derived one.

Namespace, module and effect pages list their immediate public members with
links, declaration kinds and documentation summaries. A member with no summary
is described by its own signature, unqualified by the owner the listing already
names. State modules retain the `state` qualifier, and static effects retain
`static` in their signatures.

Markdown is the default format. Built-ins live under `functions/`, user APIs
under `api/`, and additional pages under `guides/`. Names are made safe and unique
on case-insensitive filesystems; `api/index.md` is reserved for the API listing.
Multiple contributions to a namespace share its page. File documentation keeps
the source's relative path identity. Regeneration removes obsolete pages recorded
in the format's manifest, while the historical built-in `functions/*.md` tree
remains wholly generated. Unrelated files outside that tree are preserved.
Duplicate output paths, malformed manifests, and symlinks inside the destination
are rejected before writing the output set.

### State ownership `[DOC-STATE-BOUNDARIES]`

Projects containing state modules generate `api/project/state-boundaries.md` (or `.html`) from the compiler's [state inventory](../language/0025-ModulesAndNamespaces.md#state-boundary-inventory-modules-state-inventory). The page lists every state owner in deterministic qualified-name order, including private or empty modules, with private cell counts and exported owned effects. This architecture inventory intentionally names private owners but exposes no cell names, initializers or private helper APIs. It explains per-handler instance creation, appears in API navigation and offline search, and is removed on regeneration when the project no longer contains state modules. Public declaration filtering remains unchanged.

### HTML sites `[DOC-EXPORT-HTML]`

`--docs-format html` produces a complete static site with a root `index.html`,
API and built-in pages, navigation, search, and local styles. It needs no website
framework, build step, CDN, or network connection. Navigation and search work
when opened directly from the filesystem or served from a static server, including
under a URL prefix: every generated reference is relative.

For package references, pass `--docs-no-builtins` with `--docs-format html`.
The export includes package declarations and guides. The native language
reference keeps its built-in pages.

A declaration page opens with its signature in a labelled disclosure rather than
a bare block of code, expanded so the reference answers on arrival and
collapsible once it has been read. Its breadcrumb names every enclosing scope
this export documents and links each one, so a reader who arrived from search
can reach the module that owns what they are reading.

Layout adapts to mobile screens and keyboard navigation. Navigation precedes the
article in source order, which is what a screen reader needs and what would
otherwise push a phone reader past the whole reference before the page they
opened. It is therefore a disclosure: expanded on a wide screen, collapsed on a
narrow one, operable from the keyboard, and expanded in the markup itself so the
links remain present when scripting is off.

The renderer supports CommonMark plus tables, footnotes, task lists and
strikethrough. Raw HTML in Markdown is displayed as text; it cannot inject scripts
or markup into generated pages. Source code stays escaped. A link or image
destination in a scheme that executes in the reader's browser — `javascript:`,
`data:`, `vbscript:`, however spelled — is replaced with an inert one; the link
text is still shown.

Headings receive unique anchors, including repeated headings and names that
already contain numeric suffixes. Generated anchors cannot collide with page
landmarks, explicit heading IDs or footnotes. Heading attributes retain IDs and
classes for navigation and styling; executable attributes are discarded.

Internal Markdown links point to generated HTML pages. A destination is put
through the same slugging the exporter used when it wrote the target, so a link
naming the author's own filenames resolves whether it was written with spaces,
percent-encoded, relative to a parent directory, or with an anchor. A
destination carrying any other extension is an asset and is left as written.

A resolvable documentation symbol link points to the matching declaration. A
declaration answers to its qualified name and to every suffix of it, in the
`::` and the dotted spelling, so `[Money.format]` and `[format]` both reach
`shop::Money::format`.

Resolution starts in the scope the comment was written in and widens outwards,
the way name resolution does in the language: `[helper]` inside `shop::A::read`
is `shop::A::helper` where that exists, even when an unrelated `shop::B::helper`
also does. Only where no enclosing scope owns the name does a match anywhere in
the export apply, and then only if exactly one declaration answers to it. A name
two unrelated declarations both answer to resolves to neither and stays the text
the author wrote: sending a reader to the wrong declaration is worse than not
linking.

Highlighting reuses the website's own grammar module rather than a copy that
would drift. A page's JavaScript is one classic script, where a module keyword is
a syntax error that would take search and navigation down with highlighting, so
the export checks that module's shape and fails, naming the file, when it holds
anything but the single expected `export const ospreyGrammar`. Because that file
is compiled into the binary, continuous integration classifies it as compiler
code, not website content.

Search does not fetch. The index is loaded as a script, because a page opened
directly from the filesystem has an opaque origin where fetching a sibling file
fails as a cross-origin request — with nothing on the page to say why.

A page's size does not depend on how many pages the export has. The script is one
shared file, `assets/site.js`, and a page's sidebar holds one link per group plus
its own entry; the script fills in the rest from the search index. Without
scripting, each group links to its full list on the landing page.

### Additional pages `[DOC-EXPORT-PAGES]`

Repeat `--docs-page <file.md-or-directory>` to include authored Markdown. A
directory is scanned recursively for Markdown pages, preserving its relative
structure under `guides/`. A page's first level-one heading supplies its title.
Additional pages appear in navigation and search alongside generated APIs.
Missing inputs and conflicting page paths are errors.

### Themes and custom CSS `[DOC-EXPORT-CSS]`

HTML supports three templates through `--docs-theme osprey|midnight|paper`.
`osprey` uses a blue reference layout with module cards and an article outline;
`midnight` uses dark surfaces, compact spacing and monospaced details; `paper`
uses editorial serif headings and ruled lists. Typography and component layouts
vary between templates. They share semantic markup, responsive navigation and
CSS custom properties, so customization does not require replacing the renderer.

Every template holds the article to a readable measure rather than stretching
prose across a wide monitor, sets body text no smaller than the 16px browser
default, and draws the heading outline as a bounded panel in the right margin —
a rule, a border or a surface of its own — so it reads as a list of links
beside the article rather than a second column of prose. The outline is hidden
below 1180px, where there is no margin for it to sit in.

The landing page promotes project modules and authored guides before the full
reference. Navigation groups are keyboard-operable disclosures. JavaScript folds
inactive groups, adds links to article headings, highlights Osprey code without
changing its text, and provides the `/` search shortcut. Without JavaScript every
navigation group remains open and all content stays readable. Highlighting reuses
the website's language grammar and loads no network assets.

Repeat `--docs-css <file.css>` to copy custom stylesheets into the output site.
They are linked after the selected theme, in argument order. Stylesheets may
override theme properties and ordinary selectors. CSS and nondefault themes
require HTML output. Unknown themes, formats and options, and missing argument
values fail with a usage error instead of silently generating a different result.

## Tutorial videos

The videos in the [tutorials section](../../../src/toolchain/website/src/docs/tutorials/index.md) teach Osprey. The website enforces these rules in [`lib/videos.mjs`](../../../src/toolchain/website/lib/videos.mjs) and [`tests/videos.spec.js`](../../../src/toolchain/website/tests/videos.spec.js); [the checked examples plan](../../plans/tooling/checked-examples-and-video-tutorials.md) tracks the work left.

### `[DOC-TUTORIAL-VIDEO-KIND]` Tutorials and introductions are different kinds

Every entry in `src/toolchain/website/src/_data/videos.json` has `"kind": "tutorial"` or
`"kind": "intro"`. The tutorials index lists only `tutorial` entries. An
`intro` plays on its feature page (for example `agent-native` on
[Osprey Native](https://ospreynative.dev/)) and has
no page under `/docs/tutorials/`: an address that was live there only
redirects ([WEBSITE-REDIRECTS]). The proof films keep their own learning path
and are `intro` entries until they meet the tutorial rules.

### `[DOC-TUTORIAL-VIDEO-OSPREY]` A tutorial teaches Osprey

Tutorials exist to teach people Osprey: the language, its packages and its
tools. Each one is titled by the Osprey concept it teaches (effects for I/O,
type inference in the Python flavor, exports and externs, GPUI apps in
Osprey, testing by label, profiling) and uses an app only as the worked
example. A film about an app with no Osprey lesson is an `intro`.

### `[DOC-TUTORIAL-VIDEO-FINISHED]` Tutorials only for finished, working features

A tutorial teaches something a viewer can use today. A feature that is still
in progress, such as Osprey Agent, gets no tutorial and no film on the docs
home or install pages; at most a short `intro` on its own feature page.

### `[DOC-TUTORIAL-VIDEO-LENGTH]` A tutorial runs at least four minutes

A `tutorial` lasts at least 240 seconds and no more than 600 seconds (measured
`durationSeconds`). The minimum is a floor, not a target: length comes from
covering the code, never from padding or slowing the narration.

### `[DOC-TUTORIAL-VIDEO-CODE]` A tutorial shows the code it teaches

At least half of a tutorial's running time shows source code on screen at a
readable size (at least 28 px monospace at 1920x1080). Every code scene:

- shows the repository path of the file, such as
  `src/osprey/packages/chromecast/src/cast.py`, and the line range;
- highlights the lines the narration is explaining at that moment;
- shows code taken from the file at the recorded commit, never retyped or
  simplified.

### `[DOC-TUTORIAL-VIDEO-EXPLAIN]` The narration explains how the code works

For each code scene, the narration says what the highlighted code does, why it
is written that way (the effect, type or package API it uses), and what changes
when it runs. Reading the code aloud does not count. Each tutorial covers the
four steps below, in order, and has one chapter for each:

1. **Goal:** what the viewer will build or do, and the finished result
   (at most 30 seconds).
2. **Code:** a walk through the package or example source, in the order the
   program uses it.
3. **Run:** the real command, from `make help` or the page, and its real
   output or app window, with each visible effect tied back to the code that
   caused it.
4. **Change it:** one small edit the viewer can make, run again, with the
   different result shown.

### `[DOC-TUTORIAL-VIDEO-PACKAGES]` A tutorial points to the packages it uses

On screen and in the watch page's text, a tutorial links each package or
example it shows (its `src/osprey/packages/<name>` or `src/osprey/examples/<name>`
folder, and its `/docs/packages/<name>/` reference page where one exists). The
page gives the command that runs it.

### `[DOC-TUTORIAL-VIDEO-SOURCE]` Every video is built from checked-in source

Each video is a screen film in the Videos repository
(`projects/osprey/videos/<id>/`): `film.mjs` lists the scenes (code excerpts by
file and text, commands, app clips), `narration.json` holds the spoken lines,
and `film.source.html` draws the page. `./bin/factory film osprey/<id>`
renders the MP4, poster, captions and chapters. Captions come from the
narration text, so the two always match.

### `[DOC-TUTORIAL-VIDEO-FRESH]` A tutorial fails when its code drifts

The Videos factory checks each `tutorial` film against the Osprey checkout
when it publishes, and the website tests check what was published:

- every file it shows exists, and the shown lines match the file byte for
  byte, or the film is re-published;
- every command it runs is still a documented `make` target or CLI command;
- `durationSeconds`, the chapter list and the `[DOC-TUTORIAL-VIDEO-EXPLAIN]`
  chapters agree with the film's scenes.

### `[MEDIA-VIDEOS-REPO]` Videos are made in the Videos repository and committed here

The Videos repository (`github.com/MelbourneDeveloper/Videos`, `projects/osprey/`)
holds each film's source and the factory that renders it. Its `published/`
folder mirrors the paths this repository reads. `make media` copies that folder
from the Videos checkout next to this one (`../Videos`, or `VIDEOS_DIR=<path>`)
into this checkout, and the copied videos, posters and caption tracks are
committed here through Git LFS. CI, the deploy and releases read them from the
checkout: nothing downloads media at build time and no token is involved.
## Implementation and verification

The implementation is shared by the compiler, editor, CLI exporter and doctest runner. [The usage guide](../../../src/toolchain/website/src/docs/documentation.md) includes Default and ML examples extracted from the rendered page and executed by the browser suite.

From the repository root:

```sh
cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli --test cli_e2e api_docs
cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli --test cli_e2e doctests
make -C src/toolchain/website docs-html-test
```

The CLI tests check source validation, public API visibility, inferred signatures, authored pages and doctest execution. Renderer unit tests live under `src/toolchain/crates/osprey-cli/src/docs/html/tests*`. The corpus harness separately runs doctests under native memory backends and WebAssembly, rejecting output drift, malformed summaries and ARC leaks.

`make -C src/toolchain/website docs-html-test` builds the compiler and runs [the standalone Chromium checks](../../../scripts/ci/verify-docs-html.mjs). They cover generated sites opened over `file://`, all three themes, custom CSS ordering, search, links, mobile/keyboard navigation and inert Markdown.

For the [website's generated-documentation tests](../../../src/toolchain/website/tests/api-docs.spec.js), run `cd src/toolchain/website && npm test -- tests/api-docs.spec.js`. They additionally exercise HTTP hosting under a URL prefix, executable guide examples, responsive layouts and navigation without JavaScript.

Passing documentation tests does not establish that unrelated compiler, editor or application checks pass; use the current CI results for that status.
