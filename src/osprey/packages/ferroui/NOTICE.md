# @osprey/ferroui: licensing and upstream acknowledgement

The Osprey packaging, `src/capi.osp` and the tests are provided under the [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia.

## FerroUI's Osprey bindings

`@osprey/ferroui` is [FerroUI](https://github.com/wieslawsoltes/FerroUI)'s own Osprey bindings for its C ABI
(`bindings/osprey`, `src/FerroUI.CApi/include/ferroui.h`), by Wiesław Šoltés and the FerroUI contributors, taken at
the revision in `scripts/ferroui-capi-version` of [Nimblesite/osprey](https://github.com/Nimblesite/osprey) under the
MIT License (Copyright (c) Wiesław Šoltés). `src/abi_*.osp`, `src/objects_*.osp` and `src/views_*.osp` are FerroUI's
generated files as `scripts/ferroui-bindings.py` lays them (in short files that each import what they use, and C11
`bool` for FerroUI's `int8` stand-in); `src/core.osp` and `src/runtime.osp` are FerroUI's hand-written runtime with
their Osprey lints fixed; `src/capi.osp` declares the remaining `ferroui.h` functions from that header.
`LICENSES/FerroUI-MIT.txt` carries FerroUI's licence, verbatim. Reproduce it with source and binary distributions
containing that material.

Thank you to Wiesław Šoltés for FerroUI, its universal C ABI and its Osprey bindings.

## License scope

The cumulative expression is `MIT`: NIMBLESITE PTY LTD's MIT license covers its own contributions and FerroUI's MIT
License covers FerroUI's material. Upstream project names provide acknowledgement and imply no endorsement.

## Distribution

The publisher carries `LICENSE`, this acknowledgement and `LICENSES/FerroUI-MIT.txt` in the digest-pinned release.
Osprey does not redistribute FerroUI's C ABI: consumers build `libferroui_capi` from FerroUI's own source.
