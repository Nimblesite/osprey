//! A `StringBuffer` is one object with every name it has
//! ([FLAVOR-DART-CORE-CLASSES], #518).
use super::{assert_dart_project, assert_flavored_output};

const STRING_BUFFERS: &str = r"
class Printer {
  final StringBuffer _out = StringBuffer();
  int depth = 0;
  void line(String text) {
    _out.write(depth == 0 ? '' : '  ');
    _out.writeln(text);
  }

  String get text => _out.toString();
}

class Point {
  final int x;
  Point(this.x);
  @override
  String toString() => 'P$x';
}

void count(StringBuffer out, int n) {
  for (var i = 0; i < n; i++) {
    out.write(i);
    out.write(',');
  }
}

String framed(List<String> words) {
  final out = StringBuffer('start:');
  for (final word in words) {
    out.write(word);
  }
  out
    ..write('!')
    ..writeln();
  return out.toString();
}

void main() {
  final out = StringBuffer();
  print('[$out] ${out.isEmpty} ${out.length}');
  out.write('a');
  out.write(1);
  out.write(2.5);
  out.write(null);
  out.write([1, 2]);
  out.write(Point(7));
  print('$out ${out.length} ${out.isNotEmpty}');
  final same = out;
  same.write('Z');
  print(out);
  count(out, 3);
  print(out.toString());
  out.clear();
  print('[$out]');
  out.writeAll(['x', 'y', 'z'], '-');
  out.writeAll([1, 2, 3]);
  out.writeAll([Point(1), Point(2)], '+');
  out.writeCharCode(66);
  print(out);
  final printer = Printer();
  printer.line('one');
  printer.depth++;
  printer.line('two');
  print(printer.text);
  print(framed(['p', 'q']));
  void add(String text) {
    out.write(text);
  }

  add('k');
  final more = () => out.write('L');
  more();
  more();
  print(out);
}
";

/// Writes show through every name, field, parameter and closure.
#[test]
fn string_buffers_run_as_in_dart() {
    assert_flavored_output(
        "dart_string_buffers",
        "dart",
        STRING_BUFFERS,
        concat!(
            "[] true 0\n",
            "a12.5null[1, 2]P7 17 true\n",
            "a12.5null[1, 2]P7Z\n",
            "a12.5null[1, 2]P7Z0,1,2,\n",
            "[]\n",
            "x-y-z123P1+P2B\n",
            "one\n",
            "  two\n",
            "\n",
            "start:pq!\n",
            "\n",
            "x-y-z123P1+P2BkLL\n",
        ),
    );
}

const TWO_LIBRARIES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_shared_buffer"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/main.dart", "lib/report.dart"]
"#,
    ),
    (
        "lib/report.dart",
        r"
void addTotal(StringBuffer out, int total) {
  out.write('total ');
  out.writeln(total);
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'report.dart';

void main() {
  final out = StringBuffer('sum: ');
  addTotal(out, 3);
  addTotal(out, 4);
  print(out);
}
",
    ),
];

/// Two libraries of one program name the same class.
#[test]
fn a_buffer_is_shared_between_libraries() -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_shared_buffer",
        TWO_LIBRARIES,
        "sum: total 3\ntotal 4\n\n",
    )
}

/// The program's own class of that name is the one it means.
#[test]
fn a_program_can_declare_its_own_string_buffer() {
    assert_flavored_output(
        "dart_own_string_buffer",
        "dart",
        r"
class StringBuffer {
  int writes = 0;
  void write(int n) {
    writes = writes + n;
  }
}

void main() {
  final out = StringBuffer();
  out.write(2);
  out.write(3);
  print(out.writes);
}
",
        "5\n",
    );
}
