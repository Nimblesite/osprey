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
use std::sync::LazyLock;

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
    export type Iterator<T> = Iterator { items: List<T>, index: int, current: T }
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
    export fn dartRandomSeed() -> int = random() ?: nowUnixMillis()
    export type Codec<S, T> = Codec { id: int }
    export type Converter<S, T> = Converter { id: int }

    export let Zone_current: Zone = Zone { id: 0 }
    // Two halves of a UTF-16 pair are one character; half of one alone is none.
    fn dartJoinHalves(high: int, low: int) -> int = wrapAdd(wrapMul(wrapSub(high, 55296), 1024), wrapAdd(wrapSub(low, 56320), 65536))
    fn dartCharacter(code: int) -> string = fromCodePoint(code) ?: "\u{FFFD}"
    // `null` as an `any`. It always has this one type, so a read can tell it.
    export fn dartHeldNull() -> any = {
        let none: Option<int> = None
        none
    }
    fn dartSome(held: any) -> Option<any> = Some { value: held }
    fn dartSomeOf<V>(maybe: Option<V>, held: fn(V) -> Option<any>) -> Option<any> = match maybe {
        Some { value } => held(value)
        None => None
    }
    export fn dartHeld(held: any) -> Option<any> = match held {
        number: Option<int> => dartSomeOf(number, fn(v) => dartSome(v))
        _ => dartSome(held)
    }
    fn dartFound<V>(found: Result<V, string>, held: fn(V) -> Option<any>) -> Result<Option<any>, string> = match found {
        Success { value } => Success { value: held(value) }
        Error { message: _ } => Success { value: None }
    }
    // What `map` holds at `key`, where only the run knows the type of its values.
    export fn dartHeldAt(map: any, key: string) -> Result<Option<any>, string> = match map {
        m: Map<string, any> => dartFound(mapGet(m, key), dartHeld)
        m: Map<string, int> => dartFound(mapGet(m, key), fn(v) => dartSome(v))
        m: Map<string, float> => dartFound(mapGet(m, key), fn(v) => dartSome(v))
        m: Map<string, bool> => dartFound(mapGet(m, key), fn(v) => dartSome(v))
        m: Map<string, string> => dartFound(mapGet(m, key), fn(v) => dartSome(v))
        m: Map<string, Option<any>> => dartFound(mapGet(m, key), fn(v) => v)
        m: Map<string, Option<int>> => dartFound(mapGet(m, key), fn(v) => dartSomeOf(v, fn(held) => dartSome(held)))
        m: Map<string, Option<float>> => dartFound(mapGet(m, key), fn(v) => dartSomeOf(v, fn(held) => dartSome(held)))
        m: Map<string, Option<bool>> => dartFound(mapGet(m, key), fn(v) => dartSomeOf(v, fn(held) => dartSome(held)))
        m: Map<string, Option<string>> => dartFound(mapGet(m, key), fn(v) => dartSomeOf(v, fn(held) => dartSome(held)))
        _ => Error { message: "no map of single values" }
    }
    fn dartArePair(high: int, low: int) -> bool = high >= 55296 && high < 56320 && low >= 56320 && low < 57344
    // The second half of a pair went in with the first.
    fn dartCharacterAt(codes: List<int>, at: int) -> string = {
        let code = listGet(codes, at) ?: 0
        let next = listGet(codes, wrapAdd(at, 1)) ?: 0
        match dartArePair(listGet(codes, wrapSub(at, 1)) ?: 0, code) {
            true => ""
            false => match dartArePair(code, next) {
                true => dartCharacter(dartJoinHalves(code, next))
                false => dartCharacter(code)
            }
        }
    }
    export fn String_fromCharCodes(codes: List<int>) -> string =
        join(List_generate(listLength(codes), fn(at) => dartCharacterAt(codes, at)), "")
    // Dart's List.generate calls gen for 0 until count, in order.
    export fn List_generate<T>(count: int, gen: fn(int) -> T) -> List<T> = generatedFrom(0, count, gen, [])
    export fn List_filled<T>(count: int, value: T) -> List<T> = List_generate(count, fn(_index) => value)
    fn generatedFrom<T>(index: int, count: int, gen: fn(int) -> T, built: List<T>) -> List<T> = match index >= count {
        true => built
        false => generatedFrom(wrapAdd(index, 1), count, gen, listAppend(built, gen(index)))
    }
    export fn DateTime_now() -> DateTime = {
        let now = nowUnixMillis()
        DateTime { millisecondsSinceEpoch: now, microsecondsSinceEpoch: wrapMul(now, 1000) }
    }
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
    export fn identityHashCode(_a: any) -> int = 0
    // The digits of `mantissa` with the point moved `exponent` places. Dart
    // writes an exponent only below a millionth and from 10 to the 21st.
    fn dartMovedPoint(mantissa: string, exponent: int) -> string = {
        let digits = replace(mantissa, ".", "") ?: mantissa
        let count = length(digits)
        let zeros = fn(n) => substring("00000000000000000000", 0, n) ?: ""
        match exponent < 0 {
            true => match exponent < -6 {
                true => mantissa + "e" + toString(exponent)
                false => "0." + zeros(wrapSub(-1, exponent)) + digits
            }
            false => match exponent > 20 {
                true => mantissa + "e+" + toString(exponent)
                false => match count > wrapAdd(exponent, 1) {
                    true => (substring(digits, 0, wrapAdd(exponent, 1)) ?: "") + "." + (substring(digits, wrapAdd(exponent, 1), count) ?: "")
                    false => digits + zeros(wrapSub(wrapAdd(exponent, 1), count)) + ".0"
                }
            }
        }
    }
    fn dartFiniteText(text: string) -> string = match indexOf(text, "e") {
        Success { value: at } => {
            let exponent = parseInt(replace(substring(text, wrapAdd(at, 1), length(text)) ?: "", "+", "") ?: "") ?: 0
            let mantissa = substring(text, 0, at) ?: text
            match startsWith(mantissa, "-") {
                true => "-" + dartMovedPoint(substring(mantissa, 1, at) ?: "", exponent)
                false => dartMovedPoint(mantissa, exponent)
            }
        }
        Error { message: _ } => text
    }
    export fn dartDoubleText(d: float) -> string = match d - d == 0.0 {
        true => dartFiniteText(toString(d))
        false => match d == d {
            true => match d > 0.0 { true => "Infinity" false => "-Infinity" }
            false => "NaN"
        }
    }
    fn dartScalarText(v: any) -> Result<string, string> = match v {
        d: float => Success { value: dartDoubleText(d) }
        s: string => Success { value: s }
        i: int => Success { value: toString(i) }
        b: bool => Success { value: toString(b) }
        _ => Error { message: "no text" }
    }
    // The text of a value whose type only the run knows ([FLAVOR-DART-SHOW]). An
    // enum case displays as its name. An object does not say its class, nor a
    // text in a list that it is quoted.
    fn dartPlainItem(text: string) -> bool = match text == "" || text == "true" || text == "false" {
        true => true
        false => match parseInt(text) {
            Success { value: _ } => true
            Error { message: _ } => contains(text, ".") && !contains(text, " ") && !contains(text, "\"") && !contains(text, "e+") && !contains(text, "e-")
        }
    }
    fn dartPlainItems(text: string) -> bool =
        foldList(split(replace(replace(text, "[", "") ?: text, "]", "") ?: text, ", ") ?: [text], true, fn(plain, item) => plain && dartPlainItem(item))
    // What Osprey's own `attempt` gives is a `Result`, shown as Osprey does.
    fn dartIsResult(text: string) -> bool = startsWith(text, "Success(") || startsWith(text, "Error(")
    fn dartNamedText(text: string) -> Result<string, string> = match text == "None" {
        true => Success { value: "null" }
        false => match dartIsResult(text) || dartPlainItems(text) {
            true => Success { value: text }
            false => Error { message: "no text" }
        }
    }
    export fn dartErasedText(v: any) -> Result<string, string> = match dartScalarText(v) {
        Success { value: text } => Success { value: text }
        Error { message: _ } => dartNamedText(toString(v))
    }
    // The text of a lazy iterable, which is kept as a list.
    export fn dartLazyText<T>(v: T) -> Result<string, string> = match dartErasedText(v) {
        Success { value: text } => match startsWith(text, "[") {
            true => dartShortText("(" + (substring(text, 1, wrapSub(length(text), 1)) ?: "") + ")")
            false => Success { value: text }
        }
        Error { message: why } => Error { message: why }
    }
    // Dart writes an iterable's text in full up to 80 characters.
    export fn dartShortText(text: string) -> Result<string, string> = match length(text) < 80 {
        true => Success { value: text }
        false => Error { message: "long text" }
    }
    export fn dartText<T>(v: T) -> Result<string, string> = dartErasedText(v)
    export fn dartShow(v: any) -> string = dartScalarText(v) ?: toString(v)
    // A `num`. One given a whole number after its declaration holds an `int`. No
    // `int` is `-0.0` or as large as 2^63, so those are doubles.
    fn dartMaybeInt(d: float, text: string) -> bool =
        endsWith(text, ".0") && text != "-0.0" && d >= -9223372036854775808.0 && d < 9223372036854775808.0
    export fn dartNumText(v: any) -> Result<string, string> = match v {
        d: float => match dartMaybeInt(d, dartDoubleText(d)) {
            true => Error { message: "whole" }
            false => Success { value: dartDoubleText(d) }
        }
        _ => dartScalarText(v)
    }
    // Stops at the first match, as Dart does: `pred` may print, count or throw.
    // The step toward `end` is what tells a `catch` that it ends.
    fn dartListFindFrom<T>(items: List<T>, pred: fn(T) -> bool, i: int, end: int) -> int = match i < end {
        true => match dartListHolds(items, pred, i) {
            true => i
            false => dartListFindFrom(items, pred, wrapAdd(i, 1), end)
        }
        false => -1
    }
    fn dartListHolds<T>(items: List<T>, pred: fn(T) -> bool, i: int) -> bool = match listGet(items, i) {
        Success { value: v } => pred(v)
        Error { message: _ } => false
    }
    export fn dartListIndexOfBy<T>(items: List<T>, pred: fn(T) -> bool) -> int =
        dartListFindFrom(items, pred, 0, listLength(items))
    // The first match, alone in a list, or an empty one.
    export fn dartListFound<T>(items: List<T>, pred: fn(T) -> bool) -> List<T> =
        match listGet(items, dartListIndexOfBy(items, pred)) {
            Success { value: v } => [v]
            Error { message: _ } => []
        }
    export fn dartListAny<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        dartListIndexOfBy(items, pred) >= 0
    export fn dartListEvery<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        dartListIndexOfBy(items, fn(item) => !pred(item)) < 0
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
    // `1.0` is the key `1` is, so a map that may hold both takes neither for the other.
    export fn dartMapKey(k: any) -> Result<string, string> = match k {
        s: string => Success { value: s }
        f: float => match endsWith(dartDoubleText(f), ".0") {
            true => Error { message: "a whole double" }
            false => Success { value: dartNumberKey(f) }
        }
        _ => match dartScalarText(k) {
            Success { value: text } => Success { value: "__dart#" + text }
            Error { message: why } => Error { message: why }
        }
    }
    // The same in a map of `double` keys, where `1` is the key `1.0`.
    export fn dartMapNumberKey(k: any) -> Result<string, string> = match k {
        f: float => Success { value: dartNumberKey(f) }
        i: int => Success { value: dartNumberKey(toFloat(i)) }
        _ => dartMapKey(k)
    }
    // Equal numbers are one key: `-0.0` is stored as `0.0` is.
    export fn dartNumberKey(d: float) -> string = "__dart#" + dartDoubleText(d + 0.0)
    // The `int` key that `d` finds: `1.0` is `1`.
    export fn dartWholeKey(d: float) -> string = {
        let text = dartNumberKey(d)
        match endsWith(text, ".0") {
            true => substring(text, 0, wrapSub(length(text), 2)) ?: text
            false => text
        }
    }
    // What a stored key reads as.
    export fn dartKeyText(k: string) -> string = match startsWith(k, "__dart#") {
        true => substring(k, 7, length(k)) ?: k
        false => k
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
    export fn dartListAsMap<T>(items: List<T>) -> Map<string, T> =
        foldList(items, Map(), fn(acc, item) => mapSet(acc, "__dart#${toString(mapLength(acc))}", item))
    // A `Map<int, V>` key reads back as the `int` Dart promises.
    export fn dartMapIntKey(k: string) -> int = parseInt(dartKeyText(k)) ?: 0
    export fn dartMapDoubleKey(k: string) -> float = match dartKeyText(k) {
        "Infinity" => floatDiv(1.0, 0.0)
        "-Infinity" => floatDiv(-1.0, 0.0)
        text => parseFloat(text) ?: floatDiv(0.0, 0.0)
    }
    // A key of a map whose own type does not say what its keys are.
    export fn dartAnyKey(k: string) -> any = match startsWith(k, "__dart#") {
        true => dartMarkedKey(dartKeyText(k))
        false => dartErased(k)
    }
    export fn dartErased(value: any) -> any = value
    fn dartMarkedKey(text: string) -> any = match parseInt(text) {
        Success { value: i } => dartErased(i)
        Error { message: _ } => match text == "true" || text == "false" {
            true => dartErased(text == "true")
            false => dartErased(dartMapDoubleKey(text))
        }
    }
    // Whether a stored key is `null` or an enum value, which its text does not give back.
    export fn dartIsNamedKey(k: string) -> bool = match startsWith(k, "__dart#") {
        true => match dartKeyText(k) {
            "NaN" => false
            "Infinity" => false
            "-Infinity" => false
            "true" => false
            "false" => false
            text => match parseFloat(text) {
                Success { value: _ } => false
                Error { message: _ } => true
            }
        }
        false => false
    }
"##;

/// Emit `dart_core::Core` once into the batch so every Dart library can import it.
pub(super) fn install_core_lib(outputs: &mut [Parsed]) {
    /// Each file of a project is parsed by itself too, and this is the same for all.
    static CORE: LazyLock<Vec<Stmt>> = LazyLock::new(core_lib);
    let Some(first) = outputs.first_mut() else {
        return;
    };
    first.program.statements.extend(CORE.iter().cloned());
}

fn core_lib() -> Vec<Stmt> {
    let source = format!(
        "{CORE_LIB_SOURCE}{}{}{}}}\n",
        super::core_errors::core_errors_source(),
        super::error_factories::FACTORIES_SOURCE,
        super::core_strings::STRINGS_SOURCE
    );
    let mut parsed = crate::parse_program_with_flavor(&source, crate::Flavor::Default);
    super::core_errors::tag_core_errors(&mut parsed.program.statements);
    debug_assert!(
        parsed.errors.is_empty(),
        "dart_core::Core parse errors: {:?}",
        parsed.errors
    );
    parsed.program.statements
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
        if let Some(refused) = self.refuse_unsupported_class(name, pos) {
            return Some(refused);
        }
        match name {
            "Object" => Some(Expr::Integer(0)),
            "Map" | "HashMap" | "LinkedHashMap" if args.is_empty() => Some(Expr::Map(Vec::new())),
            "HashMap" | "LinkedHashMap" => Some(self.unlowered(
                &format!("`{name}` with its own `equals` or `hashCode`"),
                pos,
            )),
            "UnmodifiableMapView" => Some(self.first_arg_or(args, || Expr::Map(Vec::new()))),
            "pragma" => {
                let label = self.arg_str_or_empty(args, 0);
                Some(super::lower_forms::single_field_ctor(
                    "pragma", "name", label,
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
            _ if super::core_errors::is_core_error(name) => {
                Some(self.build_core_error(name, args, pos))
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
            ("RangeError" | "ArgumentError", _) => {
                self.lower_error_factory(owner, method, args, pos)
            }
            ("StreamController", "broadcast") => {
                self.lower_core_ctor_call("StreamController", type_args, args, pos)
            }
            ("Future" | "Uri", _) => self.lower_future_or_uri_static_call(owner, method, args, pos),
            ("DateTime", "now") => Some(positional_call("DateTime_now", Vec::new())),
            ("Zone", "current") => Some(positional_call("Zone_current", Vec::new())),
            ("String", "fromCharCode" | "fromCharCodes") => {
                let [DartArg { value, .. }] = args else {
                    return Some(self.unlowered("`String.fromCharCodes` of a range", pos));
                };
                let codes = match (method, self.lower_expr(value)) {
                    ("fromCharCode", code) => Expr::List(vec![code], Some(pos)),
                    (_, codes) => codes,
                };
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
            ("Set", "from" | "of" | "unmodifiable") => {
                let [DartArg { value, .. }] = args else {
                    return None;
                };
                let element = type_args.first().cloned().or_else(|| {
                    let ty = self.expression_type_hint(value)?;
                    super::stdlib_methods::list_element_of(&ty).cloned()
                });
                Some(self.lower_distinct(value.clone(), element.as_ref(), pos))
            }
            ("List" | "Iterable", "from" | "of" | "unmodifiable") => {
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
                Some(match args.first() {
                    Some(error) => self.lower_throw(&error.value),
                    None => nullable::raise_string(Expr::Str("Future.error".to_owned())),
                })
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
