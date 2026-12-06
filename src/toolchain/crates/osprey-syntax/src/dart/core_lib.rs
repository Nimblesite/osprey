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
                let right = substring(s, i + length(sep), length(s)) ?: ""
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

    export fn Uri_tryParse(raw: string) -> Result<Uri, Unit> = Success { value: Uri_parse(raw) }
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

    export fn Uri_resolve(u: Uri, reference: string) -> Uri = {
        match startsWith(reference, "/") || contains(reference, "://") {
            true => Uri_parse(reference)
            false => {
                let base = match endsWith(u.path, "/") {
                    true => u.path
                    false => u.path + "/"
                }
                Uri_parse(base + reference)
            }
        }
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
    export type AssertionError = AssertionError { message: Result<string, Unit> }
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
    export fn runZonedGuarded<R>(body: fn() -> R, onError: fn(any, string) -> Unit) -> Result<R, Unit> =
        Success { value: body() }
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
    export fn dartCompareTo(a: any, b: any) -> int = {
        let _a = a
        let _b = b
        0
    }
    export type Stream<T> = Stream { items: List<T> }
    export type StreamController<T> = StreamController { stream: Stream<T>, isClosed: bool }
    export type StreamSubscription<T> = StreamSubscription { active: bool }
    export type RegExpMatch = RegExpMatch { input: string, start: int, end: int, groups: List<Result<string, Unit>> }
    export type RegExp = RegExp { pattern: string, caseSensitive: bool }
    export type DateTime = DateTime { millisecondsSinceEpoch: int, microsecondsSinceEpoch: int }
    export type Comparable<T> = Comparable { value: T }
    export type MapEntry<K, V> = MapEntry { key: K, value: V }
    export type Zone = Zone { id: int }
    export type Random = Random { seed: int }
    export type Codec<S, T> = Codec { id: int }
    export type Converter<S, T> = Converter { id: int }

    export let Zone_current: Zone = Zone { id: 0 }
    export fn RangeError_checkValidRange(start: int, end: Result<int, Unit>, len: int) -> int = {
        match end {
            Success { value: e } => e
            Error { message: _ } => len
        }
    }

    export fn RangeError_checkNotNegative(value: int) -> int = value
    export fn String_fromCharCodes(codes: List<int>) -> string = ""
    export fn List_generate<T>(count: int, gen: fn(int) -> T) -> List<T> = {
        match count <= 0 {
            true => []
            false => [gen(0)]
        }
    }
    export fn DateTime_now() -> DateTime = DateTime { millisecondsSinceEpoch: 0, microsecondsSinceEpoch: 0 }
    export fn identical(a: any, b: any) -> bool = false
    export fn identityHashCode(a: any) -> int = 0
    export fn dartShow(v: any) -> string = dartMapKey(v)
    export fn dartListIndexOfBy<T>(items: List<T>, pred: fn(T) -> bool) -> int = {
        let res = foldList(items, [0, -1], fn(acc, item) => {
            let idx = listGet(acc, 0) ?: 0
            let found = listGet(acc, 1) ?: -1
            match found >= 0 {
                true => [idx + 1, found]
                false => match pred(item) {
                    true => [idx + 1, idx]
                    false => [idx + 1, -1]
                }
            }
        })
        listGet(res, 1) ?: -1
    }
    export fn dartListIndexOf<T>(items: List<T>, target: T) -> int = {
        dartListIndexOfBy(items, fn(item) => identical(item, target))
    }
    export fn dartListAny<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        listLength(filterList(items, pred)) > 0
    export fn dartListEvery<T>(items: List<T>, pred: fn(T) -> bool) -> bool =
        listLength(filterList(items, pred)) == listLength(items)
    export fn dartListExpand<T, U>(items: List<T>, f: fn(T) -> List<U>) -> List<U> =
        foldList(items, [], fn(acc, item) => listConcat(acc, f(item)))
    fn dartUnit() -> Unit = {
        let _u = 0
    }
    export fn dartListFirstOrNull<T>(items: List<T>) -> Result<T, Unit> = {
        match listGet(items, 0) {
            Success { value: v } => Success { value: v }
            Error { message: _ } => Error { message: dartUnit() }
        }
    }
    export fn dartListLastOrNull<T>(items: List<T>) -> Result<T, Unit> = {
        match listGet(items, listLength(items) - 1) {
            Success { value: v } => Success { value: v }
            Error { message: _ } => Error { message: dartUnit() }
        }
    }
    export fn dartListTake<T>(items: List<T>, n: int) -> List<T> = {
        let res = foldList(items, [], fn(acc, item) => match listLength(acc) < n {
            true => listAppend(acc, item)
            false => acc
        })
        res
    }
    export fn dartMapKey(k: any) -> string = {
        match k {
            s: string => s
            i: int => toString(i)
            f: float => toString(f)
            b: bool => toString(b)
            _ => ""
        }
    }
    export fn dartMapEntries<V>(m: Map<string, V>) -> List<MapEntry<string, V>> = {
        foldList(mapKeys(m), [], fn(acc, k) => match mapGet(m, k) {
            Success { value: v } => listAppend(acc, MapEntry { key: k, value: v })
            Error { message: _ } => acc
        })
    }
    export fn dartMapFromEntries<K, V>(entries: List<MapEntry<K, V>>) -> Map<string, V> = {
        foldList(entries, Map(), fn(acc, entry) => mapSet(acc, dartMapKey(entry.key), entry.value))
    }
    export fn dartListSkip<T>(items: List<T>, n: int) -> List<T> = {
        let total = listLength(items)
        match n >= total {
            true => []
            false => listReverse(dartListTake(listReverse(items), total - n))
        }
    }
    export fn dartListNonNulls<T>(items: List<Result<T, Unit>>) -> List<T> = {
        foldList(items, [], fn(acc, item) => match item {
            Success { value: v } => listAppend(acc, v)
            Error { message: _ } => acc
        })
    }
    fn dartListSetStep<T>(xs: List<T>, idx: int, next: T, i: int, acc: List<T>) -> List<T> = {
        match i == listLength(xs) {
            true => acc
            false => match i == idx {
                true => dartListSetStep(xs, idx, next, i + 1, listAppend(acc, next))
                false => match listGet(xs, i) {
                    Success { value: v } => dartListSetStep(xs, idx, next, i + 1, listAppend(acc, v))
                    Error { message: _ } => acc
                }
            }
        }
    }
    export fn dartListSet<T>(xs: List<T>, idx: int, next: T) -> List<T> =
        dartListSetStep(xs, idx, next, 0, [])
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
            namespace: NamespaceName::Identifier("dart_core".to_owned()),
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
        if self.project.is_none() {
            return None;
        }
        match name {
            "Object" => Some(Expr::Integer(0)),
            "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => {
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(Expr::Map(Vec::new()))
            }
            "UnmodifiableMapView" => {
                let inner = args
                    .first()
                    .map_or_else(|| Expr::Map(Vec::new()), |a| self.lower_expr(&a.value));
                Some(inner)
            }
            "Expando" => {
                let label = args
                    .first()
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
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
                let label = args
                    .first()
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                Some(Expr::TypeConstructor {
                    name: "pragma".to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "name".to_owned(),
                        value: label,
                    }],
                })
            }
            "Random" => {
                let seed = args
                    .first()
                    .map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                Some(Expr::TypeConstructor {
                    name: "Random".to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "seed".to_owned(),
                        value: seed,
                    }],
                })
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
                        FieldAssignment { name: "key".to_owned(), value: key },
                        FieldAssignment { name: "value".to_owned(), value: val },
                    ],
                })
            }
            "Uri" => Some(self.lower_uri_ctor(args)),
            "AssertionError" => {
                let msg = args
                    .first()
                    .map_or_else(nullable::null_expr, |a| {
                        let lowered = self.lower_expr(&a.value);
                        Expr::TypeConstructor {
                            name: "Success".to_owned(),
                            type_args: Vec::new(),
                            fields: vec![FieldAssignment {
                                name: "value".to_owned(),
                                value: lowered,
                            }],
                        }
                    });
                Some(Expr::TypeConstructor {
                    name: "AssertionError".to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "message".to_owned(),
                        value: msg,
                    }],
                })
            }
            "StateError" | "ArgumentError" | "RangeError" | "UnimplementedError"
            | "UnsupportedError" | "FormatException" | "Exception" | "FlutterError" => {
                let msg = args
                    .first()
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                Some(Expr::TypeConstructor {
                    name: name.to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "message".to_owned(),
                        value: msg,
                    }],
                })
            }
            "StringBuffer" => {
                let content = args
                    .first()
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                Some(Expr::TypeConstructor {
                    name: "StringBuffer".to_owned(),
                    type_args: Vec::new(),
                    fields: vec![FieldAssignment {
                        name: "content".to_owned(),
                        value: content,
                    }],
                })
            }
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
                if type_args.first().is_some_and(
                    |t| matches!(t, DartType::Named { name, .. } if name == "void"),
                ) {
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
            _ => {
                let _ = pos;
                None
            }
        }
    }

    fn lower_uri_ctor(&mut self, args: &[DartArg]) -> Expr {
        let mut named: BTreeMap<&str, Expr> = BTreeMap::new();
        for arg in args {
            if let Some(key) = &arg.name {
                drop(named.insert(key.as_str(), self.lower_expr(&arg.value)));
            }
        }
        let get = |m: &mut BTreeMap<&str, Expr>, k: &str, default: Expr| {
            m.remove(k).unwrap_or(default)
        };
        let scheme = get(&mut named, "scheme", Expr::Str(String::new()));
        let host = get(&mut named, "host", Expr::Str(String::new()));
        let port = get(&mut named, "port", Expr::Integer(0));
        let path = get(&mut named, "path", Expr::Str(String::new()));
        let query = get(&mut named, "query", Expr::Str(String::new()));
        let fragment = get(&mut named, "fragment", Expr::Str(String::new()));
        let path_segments = get(&mut named, "pathSegments", Expr::List(Vec::new(), None));
        let query_params = get(&mut named, "queryParameters", Expr::Map(Vec::new()));
        let has_scheme = Expr::Binary {
            op: ">".to_owned(),
            left: Box::new(positional_call("length", vec![scheme.clone()])),
            right: Box::new(Expr::Integer(0)),
            position: None,
        };
        let has_authority = Expr::Binary {
            op: ">".to_owned(),
            left: Box::new(positional_call("length", vec![host.clone()])),
            right: Box::new(Expr::Integer(0)),
            position: None,
        };
        Expr::TypeConstructor {
            name: "Uri".to_owned(),
            type_args: Vec::new(),
            fields: vec![
                FieldAssignment { name: "scheme".to_owned(), value: scheme },
                FieldAssignment { name: "host".to_owned(), value: host },
                FieldAssignment { name: "port".to_owned(), value: port },
                FieldAssignment { name: "path".to_owned(), value: path.clone() },
                FieldAssignment { name: "query".to_owned(), value: query.clone() },
                FieldAssignment { name: "fragment".to_owned(), value: fragment.clone() },
                FieldAssignment { name: "pathSegments".to_owned(), value: path_segments },
                FieldAssignment { name: "queryParameters".to_owned(), value: query_params },
                FieldAssignment { name: "hasScheme".to_owned(), value: has_scheme },
                FieldAssignment { name: "hasAuthority".to_owned(), value: has_authority },
                FieldAssignment {
                    name: "hasEmptyPath".to_owned(),
                    value: Expr::Binary {
                        op: "==".to_owned(),
                        left: Box::new(positional_call("length", vec![path])),
                        right: Box::new(Expr::Integer(0)),
                        position: None,
                    },
                },
                FieldAssignment {
                    name: "hasQuery".to_owned(),
                    value: Expr::Binary {
                        op: ">".to_owned(),
                        left: Box::new(positional_call("length", vec![query])),
                        right: Box::new(Expr::Integer(0)),
                        position: None,
                    },
                },
                FieldAssignment {
                    name: "hasFragment".to_owned(),
                    value: Expr::Binary {
                        op: ">".to_owned(),
                        left: Box::new(positional_call("length", vec![fragment])),
                        right: Box::new(Expr::Integer(0)),
                        position: None,
                    },
                },
                FieldAssignment { name: "origin".to_owned(), value: Expr::Str(String::new()) },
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
        if self.project.is_none() {
            return None;
        }
        match (owner, method) {
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "fromEntries") => {
                let entries = args
                    .first()
                    .map_or_else(|| Expr::List(Vec::new(), Some(pos)), |a| self.lower_expr(&a.value));
                Some(positional_call("dartMapFromEntries", vec![entries]))
            }
            ("Object", "hash" | "hashAll" | "hashAllUnordered") => {
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(Expr::Integer(0))
            }
            ("RangeError", "checkValidRange") => {
                let start = args.first().map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                let end = args.get(1).map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
                let len = args.get(2).map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                Some(positional_call("RangeError_checkValidRange", vec![start, end, len]))
            }
            ("RangeError", "checkNotNegative") => {
                let val = args.first().map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                Some(positional_call("RangeError_checkNotNegative", vec![val]))
            }
            ("RangeError", "value" | "index" | "range") | ("ArgumentError", "value" | "notNull") => {
                let msg = args
                    .iter()
                    .find_map(|a| (a.name.as_deref() == Some("message")).then(|| self.lower_expr(&a.value)))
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
            ("Future", "value" | "sync" | "microtask") => {
                let val = args
                    .first()
                    .map_or_else(|| Expr::Block { statements: Vec::new(), value: None, position: Some(pos) }, |a| self.lower_expr(&a.value));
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
                let err = args
                    .first()
                    .map_or_else(|| Expr::Str("Future.error".to_owned()), |a| self.lower_expr(&a.value));
                Some(nullable::raise_string(err))
            }
            ("Uri", "parse" | "tryParse" | "decodeComponent" | "encodeComponent" | "decodeFull" | "encodeFull") => {
                let arg = args
                    .first()
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                Some(positional_call(&format!("Uri_{method}"), vec![arg]))
            }
            ("Uri", "https" | "http") => {
                let host = args.first().map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                let path = args.get(1).map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
                let raw = Expr::Binary {
                    op: "+".to_owned(),
                    left: Box::new(Expr::Binary {
                        op: "+".to_owned(),
                        left: Box::new(Expr::Str(format!("{method}://"))),
                        right: Box::new(host),
                        position: Some(pos),
                    }),
                    right: Box::new(path),
                    position: Some(pos),
                };
                Some(positional_call("Uri_parse", vec![raw]))
            }
            ("DateTime", "now") => Some(positional_call("DateTime_now", Vec::new())),
            ("Zone", "current") => Some(positional_call("Zone_current", Vec::new())),
            ("String", "fromCharCodes") => {
                let codes = args
                    .first()
                    .map_or_else(|| Expr::List(Vec::new(), Some(pos)), |a| self.lower_expr(&a.value));
                Some(positional_call("String_fromCharCodes", vec![codes]))
            }
            ("List", "generate") => {
                let count = args.first().map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                let generator = args.get(1).map(|a| self.lower_expr(&a.value))?;
                Some(positional_call("List_generate", vec![count, generator]))
            }
            ("List" | "Set" | "Iterable", "from" | "of" | "unmodifiable") => {
                let src = args
                    .first()
                    .map_or_else(|| Expr::List(Vec::new(), Some(pos)), |a| self.lower_expr(&a.value));
                Some(src)
            }
            ("Map", "from" | "of" | "unmodifiable") => {
                let src = args
                    .first()
                    .map_or_else(|| Expr::Map(Vec::new()), |a| self.lower_expr(&a.value));
                Some(src)
            }
            _ => None,
        }
    }
}
