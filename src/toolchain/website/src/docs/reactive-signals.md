---
mlTwins: manual
layout: page
title: "Reactive signals: cached, dependency-tracked state"
description: "Osprey signals record what each value depends on, cache immutable results and rebuild only what a change affects, in apps and in tests."
permalink: /docs/reactive-signals/
---

# Rebuild only the views that depend on a change

A signal is a value that can change, such as a counter. A view built from signals should rebuild only when a signal it reads changes. In Osprey, reading a signal is an effect, so the compiler knows which signals each function reads, even through helpers. You never write a dependency list.

Below, `label` reads `count`. A handler answers the read with `1`; `signalSnapshot` records the result and what it depended on. A second handler answers `2`, and `signalRefresh` rebuilds `label` because `count` changed.

```osprey
static effect Signal<T> { read: fn() -> T }
fn count() = perform Signal<int>.read()
fn label() = "count=${count()}"
let first = {
    handle static Signal<int> { read => 1 }
    signalSnapshot(label)
}
let updated = {
    handle static Signal<int> { read => 2 }
    signalRefresh(first, signalDependencies(count), label)
}
print("${first.value} / ${updated.value}")
```

```osprey-ml
static effect Signal T
    read : Unit => T
count () = perform Signal<int>.read ()
label () = "count=${count ()}"
first =
    handle static Signal<int>
        read => 1
    signalSnapshot label
updated =
    handle static Signal<int>
        read => 2
    signalRefresh first (signalDependencies count) label
print "${first.value} / ${updated.value}"
```

This prints `count=1 / count=2`. `first` retains its original value. Each snapshot contains `value`, `dependencies`, and `revision`; the revision starts at 1 and increases when the computation rebuilds.

- `signalDependencies(work)` lists the signals `work` may read, such as `Signal<int>.read`, without running it.
- `signalSnapshot(work)` runs `work` once and keeps the result.
- `signalRefresh(cached, changed, work)` reruns `work` only if a signal it reads is in `changed`; otherwise it returns `cached`. Pass every changed signal in one call to batch an update.

The read list is cautious: both branches of an `if` count, even the one not taken. When the compiler cannot tell what a callback reads, the list contains `<unknown>` and the value always rebuilds, so a stale value is never kept. Each signal is identified by its effect and type, so two inputs that change independently need different signal types.

## The built-in signals layer

Use the prelude's `Signal<T>`, `SignalFrame`, `KeyedSnapshot<T>` and keyed refresh functions for cached regions. The compiler includes this layer on demand. Declaring your own `Signal` disables the standard layer.

Keep one frame per keyed region. `signalRefreshKeyed` refreshes it; `signalChanges` compares slice encodings to derive changed identities. Frame revisions survive a JSON round trip.

```osprey
type Route = { tab: string }
fn tab() = (perform Signal<Route>.read()).tab
fn encode(route) = JsonString(route.tab)
fn render(route, frames, changed) = {
    handle static Signal<Route> { read => Route { tab: route } }
    [signalFrame(signalRefreshKeyed(frames, "nav", changed, "", tab))]
}
let home = Route { tab: "home" }
let away = Route { tab: "away" }
let first = render("home", [], [])
let second = render("away", first, signalChanges(home, away, encode, signalDependencies(tab)))
let across = signalFramesFromJson(jsonDecode(jsonEncode(signalFramesJson(second)) ?: "") ?: JsonNull)
print("nav@${toString(signalRevisionOf(second, "nav"))} kept@${toString(signalRevisionOf(across, "nav"))}")
```

```osprey-ml
type Route =
    tab : string
tab () = (perform Signal<Route>.read ()).tab
encode route = JsonString route.tab
render (route, frames, changed) =
    handle static Signal<Route>
        read => Route(tab = route)
    [signalFrame (signalRefreshKeyed frames "nav" changed "" tab)]
home = Route(tab = "home")
away = Route(tab = "away")
first = render ("home", [], [])
second = render ("away", first, signalChanges home away encode (signalDependencies tab))
across = signalFramesFromJson (jsonDecode (jsonEncode (signalFramesJson second) ?: "") ?: JsonNull)
print "nav@${toString (signalRevisionOf second "nav")} kept@${toString (signalRevisionOf across "nav")}"
```

This prints `nav@2 kept@2`: the region rebuilt because `Route` changed, and the frames read back from JSON keep that revision for the next render. `signalRetained` supplies the snapshot to refresh for a key — an unseen or forced key carries `<unknown>` dependencies and therefore rebuilds, and its placeholder value is never reused unless nothing the region read changed. `signalForced(frames, key)` rebuilds one key at its next refresh whatever changed, and `signalRevisionOf(frames, key)` reads a key's kept revision.

Run the [complete dashboard examples](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/handlers), in Default and ML, from a checkout of [osprey-examples](https://github.com/Nimblesite/osprey-examples): `src/osprey/examples/handlers/run.sh all --demo staged-rows --check`. They rebuild only the views a change affects, and keep the rest.

The [effects specification](/spec/0017-algebraiceffects/#reactive-signals--stage-signals) defines the contract.
