---
layout: page
title: "Use C libraries and native hosts with Osprey"
description: "How Osprey Native and FerroUI use the C ABI, how to fetch a library from upstream, and how to link it without vendoring it."
permalink: /docs/c-abi/
tags: [native, interop, packages]
---

A C ABI is the binary contract between a program and a library. It covers how functions receive arguments, how values are laid out in memory and how results come back. Both sides can be written in different languages.

**Get third-party libraries from the upstream project. Avoid vendoring them.** Keep a version or commit, a verified checksum and the build instructions in your project. Fetch the matching header and library into a build cache. Leave third-party source trees, copied headers and compiled libraries out of Git.

## Two host integrations

![Osprey Native exchanges views and events with a platform host. The osprey-flutter host calls FerroUI for rendering and windows.](/assets/images/guides/abi-hosts.svg)

### Osprey Native

An [Osprey Native](https://ospreynative.dev/) app describes its UI and state in Osprey. A host draws the UI and sends events back. The native bridge lets platform code and compiled Osprey call each other. For example, a Swift host can present a SwiftUI view and send button taps to the app. See the [host implementations](https://github.com/Nimblesite/osprey-native/tree/main/src/toolchain/hosts) and [host kits](https://github.com/Nimblesite/osprey-native/blob/main/docs/specs/applications/NativeHostKits.md).

### FerroUI and osprey-flutter

[osprey-flutter](https://github.com/Nimblesite/osprey-flutter) compiles Flutter applications with Osprey's Dart flavor. Its FerroUI host uses [C declarations](https://github.com/Nimblesite/osprey-flutter/blob/main/src/osprey/hosts/ferroui/abi.ospml) for rendering and window operations. The [fetch script](https://github.com/Nimblesite/osprey-flutter/blob/main/scripts/fetch-ferroui-capi.sh) pins [FerroUI](https://github.com/wieslawsoltes/FerroUI) and caches the library, matching `ferroui.h` and license outside the project. Osprey Native also has a FerroUI host.

**Existing vendored bindings are exceptions.** Osprey Native keeps copies of some bridge inputs, and [`@osprey/ferroui` includes upstream binding files](https://github.com/Nimblesite/osprey/blob/main/src/osprey/packages/ferroui/NOTICE.md). We do **not** recommend copying those files into another project. Use a maintained binding or generate declarations at build time from the matching upstream header. Fetch the native implementation from its owner.

## Fetch and link an upstream library

This example builds SQLite from its official release and calls one C function from a native Osprey executable. It uses a private archive name so the linker cannot silently substitute a system SQLite.

![Match the declaration in version.osp to sqlite3.h and compile sqlite3.c into libdemo_sqlite.a in the build cache.](/assets/images/guides/abi-sqlite.svg)

1. Choose a release from the [SQLite download page](https://www.sqlite.org/download.html). Record the source URL and its published SHA3-256 digest together. This example pins 3.55.0. When updating, change the URL, digest and extracted directory together.
2. From the project root, run the following in a shell with `curl`, `unzip`, OpenSSL 3 and a C toolchain. This recipe was tested on macOS. Keep `target/` in `.gitignore`. The build stops before extracting the archive if verification fails.

```sh
(
  set -eu
  mkdir -p target/native
  cd target/native
  curl -fL https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip -o sqlite.zip
  expected=d1ae05ff834bde94ce8d795034d3727ea12fae09711b96703539ba580b824214
  actual=$(openssl dgst -sha3-256 sqlite.zip | awk '{print $NF}')
  test "$actual" = "$expected"
  unzip -oq sqlite.zip
  cc -c sqlite-amalgamation-3550000/sqlite3.c -o sqlite3.o
  ar rcs libdemo_sqlite.a sqlite3.o
)
```

3. Read the matching `target/native/sqlite-amalgamation-3550000/sqlite3.h`. Its [version function](https://www.sqlite.org/c3ref/libversion.html) returns a C `int`, which is `int32` on this target. Save the following as `version.osp`.

```osprey
// @linkdir: target/native
// @link: demo_sqlite
extern fn sqlite3_libversion_number() -> int32
print("${sqlite3_libversion_number()}")
```

```osprey-ml
// @linkdir: target/native
// @link: demo_sqlite
extern sqlite3_libversion_number -> int32
print "${sqlite3_libversion_number()}"
```

4. Run `osprey version.osp --run` from the same directory. The program prints `3055000`. The `@linkdir` line supplies the search directory and `@link` supplies the library name without `lib` or `.a`. Both directives also apply to `--compile`.

If upstream distributes a suitable binary, verify that release and use its matching headers instead of compiling it. Match the OS, CPU, calling convention and library version. For a shared library, the platform loader must also be able to find it at runtime. Follow upstream's license and redistribution terms.

## Choose the integration for your project

| What you need | How it works |
| --- | --- |
| Call a platform or third-party library | Declare the C signatures with [`extern`](/spec/0019-foreignfunctioninterface/). Link the system library or a verified upstream build. A platform qualifier such as `@link(windows)` limits a directive to that OS. |
| Let C call back into Osprey | Pass a named function or capture-free lambda. Follow the [callback and effect rules](/spec/0019-foreignfunctioninterface/#callbacks-and-effects-ffi-callbacks). |
| Exchange C data | Match numeric widths and record layouts. Use [checked cells and array reads](/spec/0019-foreignfunctioninterface/#checked-c-memory-ffi-checked-memory) for out-parameters. The binding must guarantee that borrowed pointers are live and the element count is correct. |
| Embed Osprey in a native application | [Apple](/spec/ioscodegen/) and [Android](/spec/androidcodegen/) app-library targets produce a static archive and a C header. The host links dependencies, supplies imported functions and calls exported functions. Follow the narrower host ABI and its string ownership rules. |
| Publish reusable bindings | Declare the native system capability in the [package manifest](https://github.com/Nimblesite/osprey-packages/blob/main/docs/specs/ecosystem/PackageManagement.md). Explain where consumers get the library and which versions you support. |

## Distribution and trust

[Homebrew and Scoop](/docs/installation/) distribute Osprey and the runtime libraries shipped with it. Installing Osprey does not supply every third-party library your program might call. Prefer the platform SDK for system APIs and the library owner's release or source for external dependencies. Keep a source pin and a repeatable fetch step in CI so a clean build works without a developer's local cache.

Calling native code crosses Osprey's memory-safety boundary. Check the ABI against the header, test on each supported target and use `--no-ffi` when native calls must be disabled.
