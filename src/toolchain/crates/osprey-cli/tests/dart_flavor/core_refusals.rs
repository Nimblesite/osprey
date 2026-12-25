//! What `dart:core` and its neighbours do that Osprey cannot yet is refused,
//! never answered with a value that is made up ([FLAVOR-DART-CORE], #518).
use super::refused_errors;

/// A program, and what it is told.
type Refusal = (&'static str, &'static str, &'static str);

const REFUSED: [Refusal; 13] = [
    (
        "pattern",
        r"void main() { print(RegExp('a').hasMatch('a')); }",
        "`RegExp.hasMatch` is not supported yet",
    ),
    (
        "match",
        r"void main() { print(RegExp('a').firstMatch('a') == null); }",
        "`RegExp.firstMatch` is not supported yet",
    ),
    (
        "split_pattern",
        r"void main() { print('a1b'.split(RegExp('[0-9]')).length); }",
        "`split` with a `RegExp` is not supported yet",
    ),
    (
        "replace_pattern",
        r"void main() { print('a1b'.replaceAll(RegExp('[0-9]'), '')); }",
        "`replaceAll` with a `RegExp` is not supported yet",
    ),
    (
        "replace_first_pattern",
        r"void main() { print('a1b'.replaceFirst(RegExp('[0-9]'), '')); }",
        "`replaceFirst` with a `RegExp` is not supported yet",
    ),
    (
        "replace_later",
        r"void main() { print('aXbX'.replaceFirst('X', '-', 2)); }",
        "`replaceFirst` with where to start is not supported yet",
    ),
    (
        "completer",
        r"void main() { final c = Completer<int>(); c.complete(1); }",
        "`Completer.complete` is not supported yet",
    ),
    (
        "stream",
        r"void main() { final s = StreamController<int>(); s.add(1); }",
        "`StreamController.add` is not supported yet",
    ),
    (
        "iterator",
        r"void main() { final i = [1, 2].iterator; print(i.moveNext()); }",
        "`Iterator.moveNext` is not supported yet",
    ),
    (
        "sorted_map",
        r"void main() { final m = SplayTreeMap<String, int>(); print(m.length); }",
        "`SplayTreeMap` is not supported yet",
    ),
    (
        "expando",
        r"void main() { final e = Expando<int>(); print(e.hashCode); }",
        "`Expando` is not supported yet",
    ),
    (
        "json",
        r"void main() { print(json.encode([1])); }",
        "`json` is not defined here",
    ),
    (
        "zone",
        r"void main() { runZonedGuarded(() => print('a'), (e, s) => print('b')); }",
        "`runZonedGuarded` is not defined here",
    ),
];

#[test]
fn a_call_with_no_answer_is_refused() -> std::io::Result<()> {
    for (name, source, wanted) in REFUSED {
        let said = refused_errors(&format!("dart_core_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    Ok(())
}
