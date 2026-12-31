# Foreign Function Interface

Osprey calls C-ABI functions through `extern fn` declarations. Declaration
grammar and ABI types are specified in [Syntax](../language/0003-Syntax.md#extern-declarations);
`--no-ffi` and `--sandbox` are specified in
[Security and Sandboxing](0016-SecurityAndSandboxing.md).

Each flavor has its own declaration spelling; both lower to `Stmt::Extern`.
ABI mapping, link directives, and linking are shared after that boundary
([FLAVOR-BOUNDARY]).

For an iOS or macOS application, the compiler also exposes Osprey functions to a C/Swift host: `--target=ios`, `--target=ios-sim` and `--target=macos` emit a static library with a generated scalar C header. Swift owns the platform APIs and supplies `extern fn` implementations. The narrower supported signatures, string ownership, initialization, and compile-time rejection of unsupported target features are specified by the [iOS application target](../platforms/0038-iOSTarget.md), with a runnable [SwiftUI example](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/ios) and [Mac graphics scenes](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/graphics) whose Swift Metal hosts Osprey calls. General native FFI features below must not be assumed available across that target's host boundary.

## Link Directives [FFI-LINK-DIRECTIVES]

A source comment directive links a system library at compile time:

```osprey
// @link: sqlite3        → clang -lsqlite3
// @linkdir: /opt/lib    → clang -L/opt/lib
```

Directives are read from the source file and passed to the compiler driver by
both `--run` and `--compile`. Each value is one process argument; no shell parses
it. Invalid library names or paths therefore fail in the compiler driver rather
than executing as commands.

A directive may name the operating system whose native executables it links:
`// @link(windows): ospgfx` and `// @linkdir(windows): src/osprey/examples/graphics` apply
when the compiler builds on Windows and are ignored elsewhere, so shared source
can carry one platform's library. `windows`, `macos` and `linux` are recognized.

An app-library target (`ios`, `ios-sim`, `macos`, `android-*`) builds an archive
whose host links every import, so it rejects an unqualified directive before any
toolchain work: link the library in the host application and declare its
functions with `extern` ([IOS-TARGET-CAPABILITIES](iOSCodegen.md#target-capability-checking-ios-target-capabilities)).
A directive qualified with a native operating system does not apply to those
targets.

## The compiler's own runtime [FFI-LINK-OWN-RUNTIME]

A compiler links the C runtime of its own release, wherever it is run from. It looks beside itself and in the folders above it, then in the checkout it was built in and the system library folder, and never in the working directory. Started through a link, it looks where the real file is, then where the link is.

`OSPREY_RUNTIME_DIR` names a folder to look in first. A host kit that carries runtime archives sets it. A relative name counts from the working directory. An archive that is not there is looked for in the usual places, and so is every archive when the name is empty or is not a folder.

Every runtime archive names the release it was built for. The release has to be the same to the letter. An archive of another release, or one that names none, is an error that names the archive and both releases, and no program is written. The rule covers every target that links an archive or the `wasm32-direct` module. The symbolic runtime of `osprey hunt` is LLVM bitcode and carries no name, so for it only the search order holds.

A checkout and a compiler built in it are both `0.0.0-dev`. Set `OSPREY_VERSION` for both builds, or for neither.

### The oldest C library [FFI-LINK-OLDEST-GLIBC]

On Linux the released compiler runs, and what it builds links, with glibc 2.39 or newer, whatever system the release was built on. Neither the compiler nor a runtime archive needs a symbol of a newer glibc. `make _check_runtime_symbols` looks up every one, and each build of the archives in CI and in a release runs it.

## Unit Returns [FFI-UNIT-RETURN]

An extern whose return type is `Unit` calls a C `void` function. Its LLVM declaration and call use `void`, with no result register; the caller receives Osprey's `Unit` value. An omitted extern return type also means `Unit`. Declare the actual return type of a C function that returns a value, even when the caller discards it.

Osprey function values retain their normal calling convention. A wrapper around a `Unit`-returning extern calls the C function with its `void` ABI and returns Osprey's `Unit` value.

## Numeric widths [FFI-NUMERIC-WIDTH]

An `extern` parameter or return of a numeric type crosses the boundary as the C type of its row in [TYPE-NUMERIC-SIZED](../language/0004-TypeSystem.md#sized-numeric-types--type-numeric-sized): the LLVM type and the C type both come from the one numeric table (`src/toolchain/crates/osprey-types/src/numeric.rs`), and the mobile ABI tables read the same row. `bool` remains `i1`.

| Type | LLVM | C | Parameter ABI |
| --- | --- | --- | --- |
| `int8` | `i8` | `int8_t` | `signext` |
| `int16` | `i16` | `int16_t` | `signext` |
| `int32` | `i32` | `int32_t` | — |
| `int` | `i64` | `int64_t` | — |
| `uint8` | `i8` | `uint8_t` | `zeroext` |
| `uint16` | `i16` | `uint16_t` | `zeroext` |
| `uint32` | `i32` | `uint32_t` | — |
| `float16` | `i16` (bits) | `uint16_t` (bits) | `zeroext` |
| `float32` | `float` | `float` | — |
| `float` | `double` | `double` | — |

The extension column applies to parameters and returns on Apple ARM64, x86 System V and wasm32. Signed 8- and 16-bit integers use `signext`; unsigned 8- and 16-bit integers and the binary16 bits use `zeroext`. AAPCS64 (including Android ARM64) and Windows x64 omit these attributes; 32-bit values need no extension attribute on these targets. The compiler's native calls, extern function values, C callbacks and mobile thunks preserve the selected convention. A C function taking `float` receives a `float` register, never a widened double. No numeric conversion is inserted on either side; a C signature that differs from the declaration is the program's error, as it is for any other extern. `float16` is the raw binary16 bits in an integer register, so it binds C `uint16_t`, never C `_Float16` or `__fp16`: those travel in floating-point registers (and a one-field `_Float16` struct is an ARM64 HFA), so declaring one as `float16` reads garbage. Wrap such a C function in a shim that takes and returns `uint16_t` bits.

```osprey
extern fn sqrtf(x: float32) -> float32
extern fn memset(p: Ptr, value: int32, count: int) -> Ptr
```

```osprey-ml
extern sqrtf (x : float32) -> float32
extern memset (p : Ptr, value : int32, count : int) -> Ptr
```

## The `Ptr` Type [FFI-PTR]

`Ptr` is an opaque C pointer (`i8*`). It also crosses the app-library C boundary as `void *` ([IOS-HOST-ABI](iOSCodegen.md#c-function-boundary-ios-host-abi)). It may appear in signatures and may be
stored or passed. It supports no arithmetic, dereference, or field access.

C out-parameters (`sqlite3_open(path, &db)`) use the runtime's **pointer cells** — themselves plain `extern fn` declarations against the bundled runtime archive, not builtins:

```osprey
extern fn osprey_ffi_cell() -> Ptr      // allocate a pointer-sized cell (pass where C expects T**)
extern fn osprey_ffi_deref(cell: Ptr) -> Ptr   // read back the pointer C wrote
extern fn osprey_ffi_free(cell: Ptr) -> int    // release the cell
extern fn osprey_ffi_null() -> Ptr             // a NULL argument
```

```osprey-ml
extern osprey_ffi_cell -> Ptr      // allocate a pointer-sized cell (pass where C expects T**)
extern osprey_ffi_deref (cell : Ptr) -> Ptr   // read back the pointer C wrote
extern osprey_ffi_free (cell : Ptr) -> int    // release the cell
extern osprey_ffi_null -> Ptr             // a NULL argument
```

## Structs by Value [FFI-STRUCT-VALUE]

A named, non-generic, non-empty, acyclic record whose fields are all C value types — any sized numeric type in [FFI-NUMERIC-WIDTH](#numeric-widths-ffi-numeric-width), `bool` (stored as 1-byte C `_Bool`), `Ptr`, or another such record — may appear as a parameter or return type of an `extern` declaration.

```osprey
type TSPoint = { row: uint32, col: uint32 }
type TSNode = { c0: uint32, c1: uint32, c2: uint32, c3: uint32, id: Ptr, tree: Ptr }

extern fn ts_tree_root_node(tree: Ptr) -> TSNode
extern fn ts_node_end_byte(node: TSNode) -> uint32
extern fn ts_node_start_point(node: TSNode) -> TSPoint
```

```osprey-ml
type TSNode =
    c0 : uint32
    c1 : uint32
    c2 : uint32
    c3 : uint32
    id : Ptr
    tree : Ptr

extern ts_tree_root_node (tree : Ptr) -> TSNode
extern ts_node_end_byte (node : TSNode) -> uint32
```

At the call boundary, Osprey never hands C its managed heap record pointer (which carries a leading 16-byte ARC header and 8-byte tag word). Instead, the compiler unpacks the record into a zero-initialized stack C struct with natural C99/C11 alignment, calls the C symbol under the target platform ABI, and re-boxes any returned C struct into a fresh Osprey heap record:

| Target ABI | Small / register-passed structs | Large / indirect structs |
| --- | --- | --- |
| **Apple ARM64** | HFA (1–4 `float32` or 1–4 `float`) in `[N x T]`; ≤8 B param `i64` / return `i{8N}`; 9–16 B `[2 x i64]` | >16 B non-HFA: caller stack copy pointer (`x0`…), return via `sret` (`x8`) |
| **Linux ARM64 (AAPCS64)** | Same as Apple ARM64 (HFA params carry `alignstack(8)`) | Same as Apple ARM64 |
| **x86-64 System V** | ≤16 B classified per eightbyte (`INTEGER` / `SSE` `float`/`double`/`<2 x float>`), spilling whole struct to `byval` if GP/SSE regs are exhausted | >16 B: `byval` param, `sret` return (`rdi`) |
| **Windows x64** | 1, 2, 4, or 8 B in `i8`/`i16`/`i32`/`i64` | 3, 5, 6, 7 B and >8 B: caller stack copy pointer, `sret` return (`rcx`) |
| **wasm32** | Single-field scalar struct passed/returned directly | All other structs: `byval` param, `sret` return |

Any record in an `extern` signature that cannot be laid out as a C value struct — anonymous records, generic records, opaque records, empty records, recursive records, or records holding a `string`, `List`, `Map`, `Result`, function, union, or other non-C field — is a compile error. User-defined unions and struct-by-value parameters/returns inside C callback function types are also rejected at compile time rather than silently lowering to `i8*`. A test holds the compiler's layout of 906 records to Clang's: size, alignment and every offset, for five targets (every record of one or two fields over ten types and of three over seven, with 8-byte and 4-byte pointers). Tests compare the ABI classes above with Clang's output too. No proof covers either yet ([PROOF-GUARD-MISSING](../tooling/ProofGuard.md#missing-proofs-proof-guard-missing)).

## Runtime ownership is closed [FFI-OWNERSHIP]

A program cannot declare an `extern fn` that takes, drops or frees memory the runtime manages, such as `fiber_release` or `osp_release`. The compiler refuses every name the runtime's headers mark `OSP_OWNERSHIP`. Frees for memory a program owns, such as `osprey_ffi_free` and `json_free`, stay open.

## Checked C memory [FFI-CHECKED-MEMORY]

Use a typed cell when C writes a number or a record through an out-parameter. These native `extern` declarations have reserved prefixes. Choose a suffix for each binding, such as `offset` or `capture`. The compiler takes the element type from the signature. It uses the same alignment, field order and padding as a C value parameter. The suffix has no effect on the layout.

| Declaration shape | What it does |
| --- | --- |
| `osprey_ffi_new_name(count: int, initial: T) -> Ptr` | Allocate a contiguous array and fill each element with `initial`. A single cell has count 1. Check for null before passing it to C. |
| `osprey_ffi_read_name(p: Ptr, index: int) -> Result<T, string>` | Copy an element out of an Osprey allocation. |
| `osprey_ffi_write_name(p: Ptr, index: int, value: T) -> bool` | Replace an element in an Osprey allocation. A refused write returns false and leaves the array unchanged. |
| `osprey_ffi_borrow_name(p: Ptr, count: int, index: int) -> Result<T, string>` | Copy one element from a live C array with the stated element count. |

Here `T` stands for a concrete [numeric type](#numeric-widths-ffi-numeric-width), `bool`, `Ptr` or a named C-compatible record. Use the exact C field types, including the underlying integer type of an enum. Read or replace a whole record, then access its fields in Osprey. A copied pointer field still borrows its pointee. For example, declare `osprey_ffi_borrow_capture` with return type `Result<Capture, string>` and pass the match's captures pointer, capture count and zero-based index before advancing the cursor.

A null address, negative index, index at or beyond the count, or unrepresentable byte span fails the read. The runtime also checks the element width and actual extent of registered allocations. Allocation returns null for a nonpositive count, overflow or allocation failure. Release a successful allocation once with `osprey_ffi_free` after its last use. Freeing a foreign pointer is refused.

**Foreign lifetime.** The binding must supply the true layout, a live pointer and a readable extent for a borrowed array. The runtime cannot infer these from an opaque C address or detect a wrong type of the same width. Keep C writes and destruction separate from reads. Never pass a freed pointer or count bytes as elements. The compiler copies through a private slot, so no address arithmetic is needed in Osprey. The normal `--no-ffi` restriction applies.

```osprey-ml
extern osprey_ffi_new_offset (count : int, initial : uint32) -> Ptr
extern osprey_ffi_read_offset (cell : Ptr, index : int) -> Result<uint32, string>
extern osprey_ffi_is_null (p : Ptr) -> int
extern osprey_ffi_free (p : Ptr) -> int
main () =
    cell = osprey_ffi_new_offset (1, 42)
    match osprey_ffi_is_null cell
        0 =>
            found = osprey_ffi_read_offset (cell, 0)
            released = osprey_ffi_free cell
            print "${found} ${released}"
        _ => print "Allocation failed"
```

## Callbacks and Effects [FFI-CALLBACKS]

A named top-level function or capture-free lambda passed to `extern fn` lowers to a raw C code pointer. Captures are a compile error. Under [ERR-FIBER](../language/0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber), a C callback handles every effect it performs, value operations included, and rejects `div` in its row. C keeps nothing but the code pointer, so it has no handlers to give back when it calls, and it may call after the `handle` that surrounded the registration has ended. Leaving an effect unhandled is a compile error. The runtime's own callbacks do keep the caller's handlers ([BUILTIN-PROCESS-EFFECTS](../runtime/0012-Built-InFunctions.md#effects-in-a-process-callback--builtin-process-effects)).

An `extern fn` without an effect row carries `div` ([ERR-DEADLINE](../language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)). Appending an explicit closed empty row `![]` — `extern fn f(...) -> T ![]`, Unit shorthand `extern fn f(...) ![]`, ML `extern f (...) -> T ![]`, or Python `@extern` paired with `@requires()` ([FLAVOR-PYTHON-EFFECT](../language/0041-PythonFlavorSyntax.md#effect-declarations--flavor-python-effect)) — is a trusted declaration that the foreign call terminates; it makes no claim about side effects, execution time or interruptibility.

## Raw TLS Sessions [FFI-TLS-CLIENT]

The native HTTP archive holds a protocol-agnostic TLS client for libraries that speak their own wire format. It and the file server and render below are compiler builtins with C signatures the compiler fixes, so a package declares no raw `extern` and the registry can classify each one ([PACKAGE-CAPABILITY-CONFINEMENT]): the TLS session, `netLocalAddress` and the file server are network reach, refused by `--no-http`; the render spawns ffmpeg, so `--sandbox` refuses it; and `--no-fs` refuses the two that read a file, `fileServerStart` and `mediaRender`. Every native archive, desktop and mobile, carries them; wasm32 refuses all ten. Bytes cross the boundary as lowercase hex text, two characters per byte, because an Osprey string cannot hold a NUL byte.

```osprey
fn tlsConnect(host: string, port: int, timeoutMs: int) -> Result<int, string>
fn tlsSendHex(handle: int, hex: string) -> Result<int, string>
fn tlsRecvHex(handle: int, count: int, timeoutMs: int) -> Result<string, string>
fn tlsStatus(handle: int) -> Result<int, string>
fn tlsClose(handle: int) -> Result<int, string>
fn netLocalAddress(host: string, port: int) -> Result<string, string>
```

`tlsConnect` requires a nonempty host, a port from 1 through 65535 and a timeout from 1 through 60000 milliseconds; invalid arguments fail before resolution or connection, on desktop and mobile. It returns a handle of at least 1, or `Error` naming the reason: bad argument, the host does not resolve, no socket, refused or timed out, all 64 sessions in use, no TLS context, or handshake failed. `tlsSendHex` returns `0`, or `Error` for an unknown handle, text that is not hex, or a failed write. `tlsRecvHex` returns exactly `count` bytes, or `Error` when they did not all arrive in time. `tlsStatus` then gives `0` ok, `1` timed out, `2` the peer closed or `3` failed, and `Error` for an unknown handle. A timed-out read keeps the bytes it has, so the next read of the same count resumes the frame. `netLocalAddress` names the local IPv4 interface that routes to a host, or returns `Error`. No handle API uses negative sentinel codes. A program that names any of these links the HTTP archive and OpenSSL. `src/toolchain/compiler/runtime/net_runtime_tests.c` tests each failure reason against a loopback OpenSSL server.

`[FFI-TLS-UNVERIFIED]` The session does not verify the peer. It exists for local devices with self-signed certificates, such as a Cast device on port 8009. `httpCreateClient` keeps mandatory verification for `https://` ([HTTP-STATUS-CLIENT](../runtime/0014-HTTP.md#status-only-client-http-status-client)).

## One-File Media Server [FFI-FILE-SERVER]

`httpListen` returns the body as an Osprey string, which cannot carry a NUL byte, so it cannot serve media. The same archive serves one file instead:

```osprey
fn fileServerStart(path: string, contentType: string, address: string) -> Result<int, string>
fn fileServerStop(port: int) -> Result<int, string>
```

`fileServerStart` binds a fresh port on `address` and returns it, or `Error` naming the reason: bad argument, the path is not a readable regular file, all 16 servers in use, the address cannot be bound, or no accept thread. The file is served at `/media` only, one thread per connection. GET returns `200` with the whole file, or `206` with `Content-Range` for `Range: bytes=start-` or `bytes=start-end` (an end past the file is clamped). A start past the end gives `416`. HEAD sends headers only. Any other path gives `404`, any other method `405`, and a malformed request line `400`. `fileServerStop` returns `0`, or `Error` when no server runs on that port.

`[FFI-FILE-SERVER-FOLDER]` When `path` is a folder, the server serves the files in it by name: `/<name>` answers that file, typed by its extension (`.m3u8` as `application/vnd.apple.mpegurl`, `.ts` as `video/mp2t`, anything else as `application/octet-stream`). Ranges, HEAD and the status codes are the same as for one file. A name containing a slash, backslash or colon, or starting with a dot, gives `404` on every platform. A symbolic link found at lookup gives `404`; on Windows the lookup refuses any reparse point. A folder request must never read outside the served folder, even if an entry changes during the request. A name that does not exist yet is waited for, for up to 120 seconds, because a renderer may still be writing it. Stopping the server ends the wait.

`[FFI-FILE-SERVER-STOP]` Stopping a server ends its connections before it returns, and only then releases what they read, so its port and slot can be reused at once. A connection still reading its request, or blocked on a peer that stopped reading, ends within a tenth of a second, and one streaming a file ends at its next chunk, so a stalled player can't hold the stop up. A request the peer leaves unfinished gets no answer.

## Visualiser Render [FFI-MEDIA-RENDER]

A Cast receiver shows still artwork for audio. A sender that wants the TV to move with the music sends video instead, rendered by the same archive:

```osprey
fn mediaRender(audio: string) -> Result<string, string>
fn mediaUnrender(folder: string) -> Result<int, string>
```

`mediaRender` makes a fresh `osprey-cast.*` folder under `TMPDIR` and at once writes `media.m3u8`: a complete VOD playlist of 4-second segments, computed from the duration `ffprobe` reports, so the receiver knows the whole length and can seek straight away. It then starts `ffmpeg` in the background. ffmpeg draws a constant-Q spectrum of the audio at 1280×720 and 30 fps and cuts `segNNNNN.ts` files on exactly those 4-second keyframes, each written under a temporary name and renamed when it is complete. A [FFI-FILE-SERVER-FOLDER] server on the folder waits for a segment that is not there yet. Rendering runs far faster than playback, so the wait happens only after a seek far ahead. Both tools get the name as `file:<name>`, so a name is never read as an option or as a web address or other protocol, even one that starts with a dash or holds a colon. Render returns the folder, or `Error` when the file does not exist, ffprobe reports no duration or one longer than 100,000 segments, ffmpeg or ffprobe is not on the `PATH`, or the platform has no `posix_spawn` (Windows). The sender then casts the audio as it is. `mediaUnrender` stops ffmpeg and deletes the folder, returning `0`, or `Error` for anything but a folder this process's render made and has not yet stopped, and for a folder that cannot be deleted; ffmpeg is stopped by then. The runtime keeps its own record of each folder and child. It reads nothing from disk to decide what to stop, so a planted folder can't get a process killed or files deleted. At most 16 renders run at once, and render returns `Error` past that. `src/toolchain/compiler/runtime/net_runtime_tests.c` serves a folder over loopback, and `@osprey/chromecast` reaches both functions through its `Wire` effect.

## Databases Are Libraries [FFI-NO-DB-BUILTINS]

Database access is not compiler surface. Database drivers use `extern fn`
declarations; the SQLite example is tested in `src/osprey/tests/regressions/db/`.
