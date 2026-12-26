//! A block with a variable of its own writes what is outside it
//! ([FLAVOR-DART-IMPERATIVE], #919).
use super::assert_flavored_output;

/// Each kind of write of the block's variable `k`, which is 5, with what Dart
/// makes of the state [`function`] sets up: `n xs m ys b.v b.l c read()`.
const WRITES: [(&str, &str); 20] = [
    ("n = k;", "5 [1, 2] {a: 1} {1} null [1] 1 1"),
    ("n += k;", "6 [1, 2] {a: 1} {1} null [1] 1 1"),
    ("n++;", "2 [1, 2] {a: 1} {1} null [1] 1 1"),
    ("xs[0] = k;", "1 [5, 2] {a: 1} {1} null [1] 1 1"),
    ("xs[1] += k;", "1 [1, 7] {a: 1} {1} null [1] 1 1"),
    ("xs.add(k);", "1 [1, 2, 5] {a: 1} {1} null [1] 1 1"),
    (
        "xs..add(k)..add(n);",
        "1 [1, 2, 5, 1] {a: 1} {1} null [1] 1 1",
    ),
    ("xs = [k];", "1 [5] {a: 1} {1} null [1] 1 1"),
    ("m['q'] = k;", "1 [1, 2] {a: 1, q: 5} {1} null [1] 1 1"),
    ("m['q'] ??= k;", "1 [1, 2] {a: 1, q: 5} {1} null [1] 1 1"),
    ("m.remove('a');", "1 [1, 2] {} {1} null [1] 1 1"),
    (
        "m.putIfAbsent('z', () => k);",
        "1 [1, 2] {a: 1, z: 5} {1} null [1] 1 1",
    ),
    ("ys.add(k);", "1 [1, 2] {a: 1} {1, 5} null [1] 1 1"),
    ("b.v = k;", "1 [1, 2] {a: 1} {1} 5 [1] 1 1"),
    ("b.v ??= k;", "1 [1, 2] {a: 1} {1} 5 [1] 1 1"),
    ("b.l.add(k);", "1 [1, 2] {a: 1} {1} null [1, 5] 1 1"),
    ("c += k;", "1 [1, 2] {a: 1} {1} null [1] 6 6"),
    ("print(n = k);", "5\n5 [1, 2] {a: 1} {1} null [1] 1 1"),
    (
        "final q = n = k; print(q);",
        "5\n5 [1, 2] {a: 1} {1} null [1] 1 1",
    ),
    ("xs.add(n++);", "2 [1, 2, 1] {a: 1} {1} null [1] 1 1"),
];

/// Statements that run `WRITE` once.
const PLAIN: [(&str, &str); 4] = [
    ("plain", "WRITE"),
    ("taken", "if (k > 1) { WRITE }"),
    ("other", "if (k < 1) { print(0); } else { WRITE }"),
    ("inner", "{ final j = k; if (j == k) { WRITE } }"),
];
const LOOPS: [(&str, &str); 4] = [
    ("counted", "for (var i = 0; i < 1; i++) { WRITE }"),
    ("each", "for (final i in [k]) { if (i == k) { WRITE } }"),
    ("again", "var go = true; while (go) { go = false; WRITE }"),
    ("once", "do { WRITE } while (k < 1);"),
];
const HANDLED: [(&str, &str); 4] = [
    ("tried", "try { WRITE } catch (e) { print(e); }"),
    ("caught", "try { throw k; } catch (e) { WRITE }"),
    ("last", "try { if (k < 1) throw k; } finally { WRITE }"),
    ("matched", "switch (k) { case 5: WRITE default: print(0); }"),
];

/// A function that makes one write inside `frame`, in a block that declares `k`.
fn function(at: usize, frame: &str, write: &str) -> String {
    let inside = frame.replace("WRITE", write);
    format!(
        "void write{at}() {{ var n = 1; var xs = [1, 2]; final m = {{'a': 1}}; final ys = {{1}};
  final b = Box(); var c = 1; final read = () => c;
  {{ final k = 5; {inside} }}
  print('$n $xs $m $ys ${{b.v}} ${{b.l}} $c ${{read()}}'); }}\n"
    )
}

/// Every write in one frame answers as Dart does.
fn assert_frames(frames: [(&str, &str); 4]) {
    for (name, frame) in frames {
        let functions = WRITES.iter().enumerate();
        let functions = functions.map(|(at, (write, _))| function(at, frame, write));
        let calls = (0..WRITES.len()).map(|at| format!("write{at}(); "));
        let source = format!(
            "class Box {{ int? v; List<int> l = [1]; void clear() {{ v = null; }} }}\n{}void main() {{ {}}}\n",
            functions.collect::<String>(),
            calls.collect::<String>()
        );
        let expected = WRITES.iter().map(|(_, state)| format!("{state}\n"));
        assert_flavored_output(
            &format!("dart_block_{name}"),
            "dart",
            &source,
            &expected.collect::<String>(),
        );
    }
}

#[test]
fn writes_in_a_block_that_declares_a_variable_are_kept() {
    assert_frames(PLAIN);
}

#[test]
fn writes_in_a_loop_in_such_a_block_are_kept() {
    assert_frames(LOOPS);
}

#[test]
fn writes_in_a_handler_in_such_a_block_are_kept() {
    assert_frames(HANDLED);
}
