//! Built-in `dart:core` / `dart:async` runtime module (`dart_core::Core`) and
//! Dart constructor/static helpers lowered onto Osprey records and functions.
use super::ast::{DartArg, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
use crate::Parsed;
use osprey_ast::{
    Expr, FieldAssignment, ImportDecl, ImportSelection, ImportTarget, NamespaceName, Position,
    Stmt, SymbolPath,
};
use std::collections::BTreeMap;

/// Osprey module providing core `dart:core` and `dart:async` types/functions
/// emitted once per multi-file Dart batch.
const CORE_LIB_SOURCE: &str = r##"namespace dart_core;

module Core {
    export type Uri = Uri {
        scheme: string,
        host: string,
        port: int,
        path: string,
        query: string,
        fragment: string,
        pathSegments: List<string>,
        queryParameters: Map<string, string>,
        hasScheme: bool,
        hasAuthority: bool,
        hasEmptyPath: bool,
        hasQuery: bool,
        hasFragment: bool,
        origin: string
    }

    fn splitOnce(s: string, sep: string) -> List<string> = {
        match indexOf(s, sep) {
            Success { value: i } => {
                let left = substring(s, 0, i) ?: ""
                let right = substring(s, wrapAdd(i, length(sep)), length(s)) ?: ""
                [left, right]
            }
            Error { message: _ } => [s]
        }
    }

    fn parseQuery(q: string) -> Map<string, string> = {
        match length(q) == 0 {
            true => Map()
            false => {
                let parts = split(q, "&") ?: []
                foldList(parts, Map(), fn(acc, part) => match length(part) == 0 {
                    true => acc
                    false => {
                        let kv = splitOnce(part, "=")
                        let k = listGet(kv, 0) ?: ""
                        let v = listGet(kv, 1) ?: ""
                        mapSet(acc, k, v)
                    }
                })
            }
        }
    }

    fn nonEmptySegments(p: string) -> List<string> = {
        let raw = split(p, "/") ?: []
        filterList(raw, fn(seg) => length(seg) > 0)
    }

    export fn Uri_parse(raw: string) -> Uri = {
        let fragParts = splitOnce(raw, "#")
        let beforeFrag = listGet(fragParts, 0) ?: ""
        let fragment = listGet(fragParts, 1) ?: ""
        let queryParts = splitOnce(beforeFrag, "?")
        let beforeQuery = listGet(queryParts, 0) ?: ""
        let query = listGet(queryParts, 1) ?: ""
        let schemeParts = splitOnce(beforeQuery, "://")
        let hasAuth = listLength(schemeParts) > 1
        let scheme = match hasAuth {
            true => listGet(schemeParts, 0) ?: ""
            false => ""
        }
        let afterScheme = match hasAuth {
            true => listGet(schemeParts, 1) ?: ""
            false => beforeQuery
        }
        let hostAndPath = match hasAuth {
            true => splitOnce(afterScheme, "/")
            false => ["", afterScheme]
        }
        let host = match hasAuth {
            true => listGet(hostAndPath, 0) ?: ""
            false => ""
        }
        let rawPath = match hasAuth {
            true => match listLength(hostAndPath) > 1 {
                true => "/" + (listGet(hostAndPath, 1) ?: "")
                false => ""
            }
            false => beforeQuery
        }
        let origin = match hasAuth {
            true => scheme + "://" + host
            false => ""
        }
        Uri {
            scheme: scheme,
            host: host,
            port: 0,
            path: rawPath,
            query: query,
            fragment: fragment,
            pathSegments: nonEmptySegments(rawPath),
            queryParameters: parseQuery(query),
            hasScheme: length(scheme) > 0,
            hasAuthority: hasAuth,
            hasEmptyPath: length(rawPath) == 0,
            hasQuery: length(query) > 0,
            hasFragment: length(fragment) > 0,
            origin: origin
        }
    }

    export fn Uri_tryParse(raw: string) -> Option<Uri> = Some { value: Uri_parse(raw) }
    export fn Uri_decodeComponent(raw: string) -> string = raw
    export fn Uri_encodeComponent(raw: string) -> string = raw
    export fn Uri_decodeFull(raw: string) -> string = raw
    export fn Uri_encodeFull(raw: string) -> string = raw

    export fn Uri_toString(u: Uri) -> string = {
        let base = match u.hasAuthority {
            true => u.scheme + "://" + u.host + u.path
            false => u.path
        }
        let withQ = match length(u.query) > 0 {
            true => base + "?" + u.query
            false => base
        }
        match length(u.fragment) > 0 {
            true => withQ + "#" + u.fragment
            false => withQ
        }
    }

    export fn Uri_removeFragment(u: Uri) -> Uri = {
        Uri {
            scheme: u.scheme,
            host: u.host,
            port: u.port,
            path: u.path,
            query: u.query,
            fragment: "",
            pathSegments: u.pathSegments,
            queryParameters: u.queryParameters,
            hasScheme: u.hasScheme,
            hasAuthority: u.hasAuthority,
            hasEmptyPath: u.hasEmptyPath,
            hasQuery: u.hasQuery,
            hasFragment: false,
            origin: u.origin
        }
    }

    // RFC 3986 5.2.4: `.` segments vanish and `..` drops the segment before it.
    fn dotStep(stack: List<string>, seg: string) -> List<string> = match seg == ".." {
        true => listDrop(stack, 1)
        false => match seg == "." || length(seg) == 0 {
            true => stack
            false => listPrepend(stack, seg)
        }
    }

    fn removeDots(path: string) -> string = {
        let segs = split(path, "/") ?: []
        let kept = join(listReverse(foldList(segs, [], dotStep)), "/")
        let last = listGet(listReverse(segs), 0) ?: ""
        let trailing = length(kept) > 0 && (length(last) == 0 || last == "." || last == "..")
        let lead = match startsWith(path, "/") { true => "/" false => "" }
        let tail = match trailing { true => "/" false => "" }
        lead + kept + tail
    }

    // RFC 3986 5.2.3: a relative path replaces the base path's last segment.
    fn mergePaths(u: Uri, path: string) -> string = match u.hasAuthority && length(u.path) == 0 {
        true => "/" + path
        false => match contains(u.path, "/") {
            false => path
            true => {
                let segs = split(u.path, "/") ?: []
                join(listReverse(listDrop(listReverse(segs), 1)), "/") + "/" + path
            }
        }
    }

    fn targetPath(u: Uri, r: Uri) -> string = match length(r.path) == 0 {
        true => u.path
        false => match startsWith(r.path, "/") {
            true => removeDots(r.path)
            false => removeDots(mergePaths(u, r.path))
        }
    }

    // RFC 3986 5.2.2: a reference with an authority stands alone; otherwise it keeps the base's
    // scheme and host, and its query too when it names neither a path nor a query.
    export fn Uri_resolve(u: Uri, reference: string) -> Uri = {
        let r = Uri_parse(reference)
        match r.hasAuthority {
            true => Uri_parse(r.scheme + "://" + r.host + removeDots(r.path) + suffix(r.query, r.fragment))
            false => {
                let query = match length(r.path) == 0 && !r.hasQuery { true => u.query false => r.query }
                let origin = match u.hasAuthority { true => u.scheme + "://" + u.host false => "" }
                Uri_parse(origin + targetPath(u, r) + suffix(query, r.fragment))
            }
        }
    }

    fn suffix(query: string, fragment: string) -> string = {
        let q = match length(query) > 0 { true => "?" + query false => "" }
        match length(fragment) > 0 { true => q + "#" + fragment false => q }
    }

    export fn Uri_resolveUri(u: Uri, reference: Uri) -> Uri = Uri_resolve(u, Uri_toString(reference))

    export type StringBuffer = StringBuffer { content: string }
    export type StateError = StateError { message: string }
    export type ArgumentError = ArgumentError { message: string }
    export type RangeError = RangeError { message: string }
    export type UnimplementedError = UnimplementedError { message: string }
    export type UnsupportedError = UnsupportedError { message: string }
    export type FormatException = FormatException { message: string }
    export type Exception = Exception { message: string }
    export type AssertionError = AssertionError { message: Option<string> }
    export type FlutterError = FlutterError { message: string }
    export type ByteData = ByteData { lengthInBytes: int }
    export type Expando<T> = Expando { name: string }
    export type pragma = pragma { name: string }
    export fn FlutterError_reportError(details: any) -> Unit = {
        let _d = details
    }
    export fn FlutterError_dumpErrorToConsole(details: any) -> Unit = {
        let _d = details
    }
    export let StackTrace_empty: string = ""
    export let StackTrace_current: string = ""
    export fn scheduleMicrotask(f: fn() -> Unit) -> Unit = f()
    export fn runZonedGuarded<R>(body: fn() -> R, _onError: fn(any, string) -> Unit) -> Option<R> =
        Some { value: body() }
    export type Iterator<T> = Iterator { items: List<T>, index: int, current: T }
    export fn dartSplit(text: string, separator: string) -> List<string> = match separator == "" {
        true => List_generate(length(text), fn(at) => substring(text, at, wrapAdd(at, 1)) ?: "")
        false => split(text, separator) ?: []
    }
    export fn dartIterator<T>(items: List<T>) -> Iterator<T> = {
        let cur = match listGet(items, 0) {
            Success { value: v } => v
            Error { message: _ } => dartUnfilled()
        }
        Iterator { items: items, index: -1, current: cur }
    }
    fn dartUnfilled<T>() -> T = dartUnfilled()
    export type SynchronousFuture<T> = SynchronousFuture { value: T }
    export type Completer<T> = Completer { future: T, isCompleted: bool }
    export type Comparator<T> = fn(T, T) -> int
    fn dartOrder(before: bool, after: bool) -> int = match before {
        true => -1
        false => match after { true => 1 false => 0 }
    }
    export fn dartCompareInts(a: int, b: int) -> int = dartOrder(a < b, a > b)
    export fn dartCompareStrings(a: string, b: string) -> int = dartOrder(a < b, a > b)
    // Dart puts NaN after every other number.
    export fn dartCompareFloats(a: float, b: float) -> int = match a == a && b == b {
        true => dartOrder(a < b, a > b)
        false => dartOrder(a == a, b == b)
    }
    export type Stream<T> = Stream { items: List<T> }
    export type StreamController<T> = StreamController { stream: Stream<T>, isClosed: bool }
    export type StreamSubscription<T> = StreamSubscription { active: bool }
    export type RegExpMatch = RegExpMatch { input: string, start: int, end: int, groups: List<Option<string>> }
    export type RegExp = RegExp { pattern: string, caseSensitive: bool }
    export type DateTime = DateTime { millisecondsSinceEpoch: int, microsecondsSinceEpoch: int }
    export type Comparable<T> = Comparable { value: T }
    export type MapEntry<K, V> = MapEntry { key: K, value: V }
    export type Zone = Zone { id: int }
    export type Random = Random { seed: int }
    export type Codec<S, T> = Codec { id: int }
    export type Converter<S, T> = Converter { id: int }

    export let Zone_current: Zone = Zone { id: 0 }
    export fn RangeError_checkValidRange(_start: int, end: Option<int>, len: int) -> int = {
        match end {
            Some { value: e } => e
            None => len
        }
    }

    export fn RangeError_checkNotNegative(value: int) -> int = value
    export fn String_fromCharCodes(_codes: List<int>) -> string = ""
    // Dart's List.generate calls gen for 0 until count, in order.
    export fn List_generate<T>(count: int, gen: fn(int) -> T) -> List<T> = generatedFrom(0, count, gen, [])
    export fn List_filled<T>(count: int, value: T) -> List<T> = List_generate(count, fn(_index) => value)
    fn generatedFrom<T>(index: int, count: int, gen: fn(int) -> T, built: List<T>) -> List<T> = match index >= count {
        true => built
        false => generatedFrom(wrapAdd(index, 1), count, gen, listAppend(built, gen(index)))
    }
    export fn DateTime_now() -> DateTime = DateTime { millisecondsSinceEpoch: 0, microsecondsSinceEpoch: 0 }
    export fn dartIntModSign(r: int, b: int) -> int = match r < 0 {
        true => match b < 0 { true => wrapSub(r, b) false => wrapAdd(r, b) }
        false => r
    }
    export fn dartFloatMod(a: float, b: float) -> float = {
        let r = fmod(a, b)
        match r < 0.0 { true => match b < 0.0 { true => r - b false => r + b } false => r }
    }
    export fn dartRound(x: float) -> float = {
        let t = trunc(x)
        let d = x - t
        match d >= 0.5 { true => t + 1.0 false => match d <= -0.5 { true => t - 1.0 false => t } }
    }
    export fn dartMapAddAll<V>(m: Map<string, V>, other: Map<string, V>) -> Map<string, V> =
        foldList(dartMapEntries(other), m, fn(acc, e) => mapSet(acc, e.key, e.value))
    export fn identical(_a: any, _b: any) -> bool = false
    export fn identityHashCode(_a: any) -> int = 0
    export fn dartShow(v: any) -> string = dartMapKey(v) ?: ""
    export fn dartListIndexOfBy<T>(items: List<T>, pred: fn(T) -> bool) -> int = {
        let res = foldList(items, [0, -1], fn(acc, item) => {
            let idx = listGet(acc, 0) ?: 0
            let found = listGet(acc, 1) ?: -1
            match found >= 0 {
                true => [wrapAdd(idx, 1), found]
                false => match pred(item) {
                    true => [wrapAdd(idx, 1), idx]
                    false => [wrapAdd(idx, 1), -1]
                }
            }
        })
        listGet(res, 1) ?: -1
    }
    export fn dartListAny<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        listLength(filterList(items, pred)) > 0
    export fn dartListEvery<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        listLength(filterList(items, pred)) == listLength(items)
    export fn dartListExpand<T, U>(items: List<T>, f: fn(T) -> List<U>) -> List<U> =
        foldList(items, [], fn(acc, item) => listConcat(acc, f(item)))
    export fn dartListFirstOrNull<T>(items: List<T>) -> Option<T> = {
        match listGet(items, 0) {
            Success { value: v } => Some { value: v }
            Error { message: _ } => None
        }
    }
    export fn dartListSingleOrNull<T>(items: List<T>) -> Option<T> = match listLength(items) == 1 {
        true => dartListFirstOrNull(items)
        false => None
    }
    export fn dartListAtMostOne<T>(items: List<T>) -> Result<List<T>, string> = match listLength(items) > 1 {
        true => Error { message: "" }
        false => Success { value: items }
    }
    export fn dartListLastOrNull<T>(items: List<T>) -> Option<T> = {
        match listGet(items, wrapSub(listLength(items), 1)) {
            Success { value: v } => Some { value: v }
            Error { message: _ } => None
        }
    }
    export fn dartListTake<T>(items: List<T>, n: int) -> List<T> = {
        let res = foldList(items, [], fn(acc, item) => match listLength(acc) < n {
            true => listAppend(acc, item)
            false => acc
        })
        res
    }
    // The text a map key of a type only the run knows is stored as ([FLAVOR-DART-MAP-KEYS]).
    export fn dartMapKey(k: any) -> Result<string, string> = {
        match k {
            s: string => Success { value: s }
            i: int => Success { value: toString(i) }
            f: float => Success { value: toString(f) }
            b: bool => Success { value: toString(b) }
            _ => Error { message: "no text" }
        }
    }
    export fn dartMapEntries<V>(m: Map<string, V>) -> List<MapEntry<string, V>> = dartMapEntriesAs(m, fn(k) => k)
    export fn dartMapEntriesAs<K, V>(m: Map<string, V>, key: fn(string) -> K) -> List<MapEntry<K, V>> = {
        foldList(mapKeys(m), [], fn(acc, k) => match mapGet(m, k) {
            Success { value: v } => listAppend(acc, MapEntry { key: key(k), value: v })
            Error { message: _ } => acc
        })
    }
    fn dartMapEntryAdded<V>(made: Result<Map<string, V>, string>, key: Result<string, string>, value: V) -> Result<Map<string, V>, string> = match made {
        Success { value: m } => match key {
            Success { value: k } => Success { value: mapSet(m, k, value) }
            Error { message: why } => Error { message: why }
        }
        Error { message: why } => Error { message: why }
    }
    export fn dartMapFromEntries<K, V>(entries: List<MapEntry<K, V>>) -> Result<Map<string, V>, string> =
        foldList(entries, Success { value: Map() }, fn(acc, entry) => dartMapEntryAdded(acc, dartMapKey(entry.key), entry.value))
    export fn dartMapChanged<K, V, L, W>(entries: List<MapEntry<K, V>>, change: fn(K, V) -> MapEntry<L, W>) -> List<MapEntry<L, W>> =
        mapList(entries, fn(entry) => change(entry.key, entry.value))
    export fn dartListSkip<T>(items: List<T>, n: int) -> List<T> = {
        let total = listLength(items)
        match n >= total {
            true => []
            false => listReverse(dartListTake(listReverse(items), wrapSub(total, n)))
        }
    }
    // `Some(value)` with the payload erased at the parameter ([TYPE-ANY-REIFIED]).
    export fn dartSomeAny(value: any) -> Option<any> = Some { value: value }
    export fn dartListNonNulls<T>(items: List<Option<T>>) -> List<T> = {
        foldList(items, [], fn(acc, item) => match item {
            Some { value: v } => listAppend(acc, v)
            None => acc
        })
    }
    // `items` with `more` in place of what is in `[from, to)`, an in-place write of a Dart list.
    export fn dartListSplice<T>(items: List<T>, from: int, to: int, more: List<T>) -> Result<List<T>, string> =
        match 0 <= from && from <= to && to <= listLength(items) {
            true => Success { value: listConcat(listConcat(listTake(items, from), more), listDrop(items, to)) }
            false => Error { message: "out of range" }
        }
    export fn dartListWithoutFirst<T>(items: List<T>, pred: fn(T) -> bool) -> List<T> = {
        let at = dartListIndexOfBy(items, pred)
        match at < 0 {
            true => items
            false => listConcat(listTake(items, at), listDrop(items, wrapAdd(at, 1)))
        }
    }
    export fn dartMapWhere<V>(m: Map<string, V>, keep: fn(string, V) -> bool) -> Map<string, V> =
        foldList(dartMapEntries(m), m, fn(acc, e) => match keep(e.key, e.value) {
            true => acc
            false => mapRemove(acc, e.key)
        })
    export fn dartMapUpdated<V>(m: Map<string, V>, change: fn(string, V) -> V) -> Map<string, V> =
        foldList(dartMapEntries(m), m, fn(acc, e) => mapSet(acc, e.key, change(e.key, e.value)))
    export fn dartMapAddEntries<K, V>(m: Map<string, V>, more: List<MapEntry<K, V>>, key: fn(MapEntry<K, V>) -> string) -> Map<string, V> =
        foldList(more, m, fn(acc, e) => mapSet(acc, key(e), e.value))
    type Distinct<T> = Distinct { seen: Map<string, bool>, kept: List<T> }
    fn distinctStep<T>(acc: Distinct<T>, item: T, key: string) -> Distinct<T> = match mapContains(acc.seen, key) {
        true => acc
        false => Distinct { seen: mapSet(acc.seen, key, true), kept: listAppend(acc.kept, item) }
    }
    // The elements a Dart set of `items` holds, told apart by `key`.
    export fn dartDistinctBy<T>(items: List<T>, key: fn(T) -> string) -> List<T> = {
        let done = foldList(items, Distinct { seen: Map(), kept: [] }, fn(acc, item) => distinctStep(acc, item, key(item)))
        done.kept
    }
    export fn dartDistinct<T>(items: List<T>, same: fn(T, T) -> bool) -> List<T> =
        foldList(items, [], fn(acc, item) => match dartListAny(acc, fn(kept) => same(kept, item)) {
            true => acc
            false => listAppend(acc, item)
        })
    // Dart's `List.asMap()` keys every element by its index, `0` first (#733).
    fn dartListAsMapStep<T>(xs: List<T>, i: int, acc: Map<string, T>) -> Map<string, T> = {
        match listGet(xs, i) {
            Success { value: v } => dartListAsMapStep(xs, wrapAdd(i, 1), mapSet(acc, toString(i), v))
            Error { message: _ } => acc
        }
    }
    export fn dartListAsMap<T>(items: List<T>) -> Map<string, T> = dartListAsMapStep(items, 0, Map())
    // A `Map<int, V>` key stored as its `toString` reads back as the `int` Dart promises.
    export fn dartMapIntKey(k: string) -> int = parseInt(k) ?: 0
    export fn dartAnyKey(k: string) -> any = k
    export fn dartMapDoubleKey(k: string) -> float = parseFloat(k) ?: 0.0
}
"##;

/// Emit `dart_core::Core` once into the batch so every Dart library can import it.
pub(super) fn install_core_lib(outputs: &mut [Parsed]) {
    let Some(first) = outputs.first_mut() else {
        return;
    };
    let parsed = crate::parse_program_with_flavor(CORE_LIB_SOURCE, crate::Flavor::Default);
    debug_assert!(
        parsed.errors.is_empty(),
        "dart_core::Core parse errors: {:?}",
        parsed.errors
    );
    first.program.statements.extend(parsed.program.statements);
}

/// Wildcard import `import dart_core::Core::*;` injected into each multi-file Dart library.
pub(super) fn core_lib_import() -> Stmt {
    Stmt::Import(ImportDecl {
        target: ImportTarget {
            namespace: NamespaceName::Identifier(super::BUNDLED_NAMESPACE.to_owned()),
            path: SymbolPath::single("Core".to_owned()),
        },
        selection: ImportSelection::Wildcard,
        alias: None,
        position: None,
    })
}

impl Lowerer<'_> {
    /// Lower constructor calls for built-in `dart:core` / `dart:async` types.
    pub(super) fn lower_core_ctor_call(
        &mut self,
        name: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let _ = self.project?;
        match name {
            "Object" => Some(Expr::Integer(0)),
            "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => {
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(Expr::Map(Vec::new()))
            }
            "UnmodifiableMapView" => Some(self.first_arg_or(args, || Expr::Map(Vec::new()))),
            "Expando" => {
                let label = self.arg_str_or_empty(args, 0);
                let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
                Some(Expr::TypeConstructor {
                    name: "Expando".to_owned(),
                    type_args: targs,
                    fields: vec![FieldAssignment {
                        name: "name".to_owned(),
                        value: label,
                    }],
                })
            }
            "pragma" => {
                let label = self.arg_str_or_empty(args, 0);
                Some(super::lower_forms::single_field_ctor(
                    "pragma", "name", label,
                ))
            }
            "Random" => {
                let seed = self.first_arg_or(args, || Expr::Integer(0));
                Some(super::lower_forms::single_field_ctor(
                    "Random", "seed", seed,
                ))
            }
            "MapEntry" => {
                let key = args
                    .first()
                    .map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
                let val = args
                    .get(1)
                    .map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
                let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
                Some(Expr::TypeConstructor {
                    name: "MapEntry".to_owned(),
                    type_args: targs,
                    fields: vec![
                        FieldAssignment {
                            name: "key".to_owned(),
                            value: key,
                        },
                        FieldAssignment {
                            name: "value".to_owned(),
                            value: val,
                        },
                    ],
                })
            }
            "Uri" => Some(self.lower_uri_ctor(args)),
            "AssertionError" => {
                let msg = args.first().map_or_else(nullable::null_expr, |a| {
                    nullable::some_expr(self.lower_expr(&a.value))
                });
                Some(super::lower_forms::single_field_ctor(
                    "AssertionError",
                    "message",
                    msg,
                ))
            }
            "StateError" | "ArgumentError" | "RangeError" | "UnimplementedError"
            | "UnsupportedError" | "FormatException" | "Exception" | "FlutterError" => {
                let msg = self.arg_str_or_empty(args, 0);
                Some(super::lower_forms::single_field_ctor(name, "message", msg))
            }
            "StringBuffer" => {
                let content = self.arg_str_or_empty(args, 0);
                Some(super::lower_forms::single_field_ctor(
                    "StringBuffer",
                    "content",
                    content,
                ))
            }
            "RegExp" | "SynchronousFuture" | "Completer" | "StreamController" => {
                self.lower_async_or_regexp_ctor(name, type_args, args, pos)
            }
            _ => {
                let _ = pos;
                None
            }
        }
    }

    fn lower_async_or_regexp_ctor(
        &mut self,
        name: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match name {
            "RegExp" => {
                let pattern = args
                    .iter()
                    .find(|a| a.name.is_none())
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                let case_sensitive = args
                    .iter()
                    .find(|a| a.name.as_deref() == Some("caseSensitive"))
                    .map_or(Expr::Bool(true), |a| self.lower_expr(&a.value));
                Some(Expr::TypeConstructor {
                    name: "RegExp".to_owned(),
                    type_args: Vec::new(),
                    fields: vec![
                        FieldAssignment {
                            name: "pattern".to_owned(),
                            value: pattern,
                        },
                        FieldAssignment {
                            name: "caseSensitive".to_owned(),
                            value: case_sensitive,
                        },
                    ],
                })
            }
            "SynchronousFuture" => {
                if type_args
                    .first()
                    .is_some_and(|t| matches!(t, DartType::Named { name, .. } if name == "void"))
                {
                    for arg in args {
                        drop(self.lower_expr(&arg.value));
                    }
                    return Some(Expr::Block {
                        statements: Vec::new(),
                        value: None,
                        position: Some(pos),
                    });
                }
                let val = args
                    .first()
                    .map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
                Some(val)
            }
            "Completer" => {
                let targs: Vec<_> = if type_args.is_empty() {
                    vec![osprey_ast::TypeExpr::named("any")]
                } else {
                    type_args.iter().map(|t| self.lower_type(t)).collect()
                };
                let future = self.ctor_default_for_type(type_args.first(), pos);
                Some(Expr::TypeConstructor {
                    name: "Completer".to_owned(),
                    type_args: targs,
                    fields: vec![
                        FieldAssignment {
                            name: "future".to_owned(),
                            value: future,
                        },
                        FieldAssignment {
                            name: "isCompleted".to_owned(),
                            value: Expr::Bool(false),
                        },
                    ],
                })
            }
            "StreamController" => {
                let targs: Vec<_> = type_args.iter().map(|t| self.lower_type(t)).collect();
                Some(Expr::TypeConstructor {
                    name: "StreamController".to_owned(),
                    type_args: targs.clone(),
                    fields: vec![
                        FieldAssignment {
                            name: "stream".to_owned(),
                            value: Expr::TypeConstructor {
                                name: "Stream".to_owned(),
                                type_args: targs,
                                fields: vec![FieldAssignment {
                                    name: "items".to_owned(),
                                    value: Expr::List(Vec::new(), None),
                                }],
                            },
                        },
                        FieldAssignment {
                            name: "isClosed".to_owned(),
                            value: Expr::Bool(false),
                        },
                    ],
                })
            }
            _ => None,
        }
    }

    fn lower_uri_ctor(&mut self, args: &[DartArg]) -> Expr {
        let mut named: BTreeMap<&str, Expr> = BTreeMap::new();
        for arg in args {
            if let Some(key) = &arg.name {
                drop(named.insert(key.as_str(), self.lower_expr(&arg.value)));
            }
        }
        let get =
            |m: &mut BTreeMap<&str, Expr>, k: &str, default: Expr| m.remove(k).unwrap_or(default);
        let assign = |name: &str, value: Expr| FieldAssignment {
            name: name.to_owned(),
            value,
        };
        let len_cmp = |op: &str, value: Expr| {
            super::lower_forms::bin_op(
                op,
                positional_call("length", vec![value]),
                Expr::Integer(0),
                None,
            )
        };
        let scheme = get(&mut named, "scheme", Expr::Str(String::new()));
        let host = get(&mut named, "host", Expr::Str(String::new()));
        let port = get(&mut named, "port", Expr::Integer(0));
        let path = get(&mut named, "path", Expr::Str(String::new()));
        let query = get(&mut named, "query", Expr::Str(String::new()));
        let fragment = get(&mut named, "fragment", Expr::Str(String::new()));
        let path_segments = get(&mut named, "pathSegments", Expr::List(Vec::new(), None));
        let query_params = get(&mut named, "queryParameters", Expr::Map(Vec::new()));
        Expr::TypeConstructor {
            name: "Uri".to_owned(),
            type_args: Vec::new(),
            fields: vec![
                assign("scheme", scheme.clone()),
                assign("host", host.clone()),
                assign("port", port),
                assign("path", path.clone()),
                assign("query", query.clone()),
                assign("fragment", fragment.clone()),
                assign("pathSegments", path_segments),
                assign("queryParameters", query_params),
                assign("hasScheme", len_cmp(">", scheme)),
                assign("hasAuthority", len_cmp(">", host)),
                assign("hasEmptyPath", len_cmp("==", path)),
                assign("hasQuery", len_cmp(">", query)),
                assign("hasFragment", len_cmp(">", fragment)),
                assign("origin", Expr::Str(String::new())),
            ],
        }
    }

    /// Lower static calls on core Dart classes (`Object.hash`, `RangeError.checkValidRange`,
    /// `ArgumentError.value`, `StreamController.broadcast`, `Future.value`, etc.).
    pub(super) fn lower_core_static_call(
        &mut self,
        owner: &str,
        method: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let _ = self.project?;
        match (owner, method) {
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "fromEntries") => {
                let [DartArg { value, .. }] = args else {
                    return None;
                };
                Some(self.lower_from_entries(value, pos))
            }
            ("Object", "hash" | "hashAll" | "hashAllUnordered") => {
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(Expr::Integer(0))
            }
            ("RangeError", "checkValidRange") => {
                let start = args
                    .first()
                    .map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                let end = args
                    .get(1)
                    .map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
                let len = args
                    .get(2)
                    .map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                Some(positional_call(
                    "RangeError_checkValidRange",
                    vec![start, end, len],
                ))
            }
            ("RangeError", "checkNotNegative") => {
                let val = args
                    .first()
                    .map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                Some(positional_call("RangeError_checkNotNegative", vec![val]))
            }
            ("RangeError", "value" | "index" | "range")
            | ("ArgumentError", "value" | "notNull") => {
                let msg = args
                    .iter()
                    .find_map(|a| {
                        (a.name.as_deref() == Some("message")).then(|| self.lower_expr(&a.value))
                    })
                    .unwrap_or_else(|| Expr::Str(format!("{owner}.{method}")));
                Some(Expr::TypeConstructor {
                    name: owner.to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "message".to_owned(),
                        value: msg,
                    }],
                })
            }
            ("StreamController", "broadcast") => {
                self.lower_core_ctor_call("StreamController", type_args, args, pos)
            }
            ("Future" | "Uri", _) => self.lower_future_or_uri_static_call(owner, method, args, pos),
            ("DateTime", "now") => Some(positional_call("DateTime_now", Vec::new())),
            ("Zone", "current") => Some(positional_call("Zone_current", Vec::new())),
            ("String", "fromCharCodes") => {
                let codes = self.first_arg_or(args, || Expr::List(Vec::new(), Some(pos)));
                Some(positional_call("String_fromCharCodes", vec![codes]))
            }
            ("List", "filled") => {
                let [count, value, ..] = args else {
                    return None;
                };
                let parts = [count, value].map(|arg| self.lower_expr(&arg.value));
                Some(positional_call("List_filled", parts.into()))
            }
            ("List", "generate") => {
                let count = self.first_arg_or(args, || Expr::Integer(0));
                let int_ty = DartType::Named {
                    name: "int".to_owned(),
                    args: Vec::new(),
                    pos,
                };
                let generator = args
                    .get(1)
                    .map(|a| self.lower_list_callback(&a.value, Some(&int_ty)))?;
                Some(positional_call("List_generate", vec![count, generator]))
            }
            ("List" | "Set" | "Iterable", "from" | "of" | "unmodifiable") => {
                Some(self.first_arg_or(args, || Expr::List(Vec::new(), Some(pos))))
            }
            ("Map", "from" | "of" | "unmodifiable") => {
                Some(self.first_arg_or(args, || Expr::Map(Vec::new())))
            }
            _ => None,
        }
    }

    fn lower_future_or_uri_static_call(
        &mut self,
        owner: &str,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match (owner, method) {
            ("Future", "value" | "sync" | "microtask") => {
                let val = args.first().map_or_else(
                    || Expr::Block {
                        statements: Vec::new(),
                        value: None,
                        position: Some(pos),
                    },
                    |a| self.lower_expr(&a.value),
                );
                if method == "value" {
                    Some(val)
                } else {
                    Some(Expr::Call {
                        function: Box::new(val),
                        arguments: Vec::new(),
                        named_arguments: Vec::new(),
                    })
                }
            }
            ("Future", "error") => {
                self.raises_null_check = true;
                let err = args.first().map_or_else(
                    || Expr::Str("Future.error".to_owned()),
                    |a| self.lower_expr(&a.value),
                );
                Some(nullable::raise_string(err))
            }
            (
                "Uri",
                "parse" | "tryParse" | "decodeComponent" | "encodeComponent" | "decodeFull"
                | "encodeFull",
            ) => {
                let arg = self.arg_str_or_empty(args, 0);
                Some(positional_call(&format!("Uri_{method}"), vec![arg]))
            }
            ("Uri", "https" | "http") => {
                let host = self.arg_str_or_empty(args, 0);
                let path = self.arg_str_or_empty(args, 1);
                let raw = super::lower_forms::bin_op(
                    "+",
                    super::lower_forms::bin_op(
                        "+",
                        Expr::Str(format!("{method}://")),
                        host,
                        Some(pos),
                    ),
                    path,
                    Some(pos),
                );
                Some(positional_call("Uri_parse", vec![raw]))
            }
            _ => None,
        }
    }
}
