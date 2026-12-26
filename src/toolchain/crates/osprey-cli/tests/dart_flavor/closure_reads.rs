//! Locals a closure reads and the code after it writes
//! ([FLAVOR-DART-MIRRORED-LOCALS], #899).
use super::{assert_flavored_output, refused_errors};

const MIRRORED: &str = r"
void main() {
  var a = 1;
  int g() => a;
  a = 2;
  print(g());
  var s = 'x';
  final show = () => '<$s>';
  s += 'y';
  print('${show()} $s');
  final each = <int Function()>[];
  for (var i = 0; i < 3; i++) {
    each.add(() => i);
  }
  final inner = <int Function()>[];
  for (final i in [4, 5]) {
    var j = i;
    inner.add(() => j);
    j += 10;
  }
  var k = 0;
  final outer = <int Function()>[];
  while (k < 3) {
    outer.add(() => k);
    k++;
  }
  print([each, inner, outer].map((fs) => fs.map((f) => f()).toList()).toList());
  int? n;
  int? r() => n;
  print(r());
  n = 5;
  print('${n + 1} ${r()}');
  final xs = [1];
  int len() => xs.length;
  xs.add(2);
  print(len());
  int moved(int p) {
    int q() => p;
    p += 1;
    return q();
  }
  print(moved(1));
  String? err;
  void report() {
    print(err ?? 'none');
  }
  report();
  if (xs.length > 1) {
    err = 'bad';
  }
  report();
  if (err != null) {
    print(err.length);
  }
  late int w;
  int rw() => w;
  w = 3;
  print(rw());
}
";

/// Each closure sees the last write to the variable of its own scope.
#[test]
fn mirrored_run_as_in_dart() {
    assert_flavored_output(
        "dart_mirrored",
        "dart",
        MIRRORED,
        concat!(
            "2\n",
            "<xy> xy\n",
            "[[0, 1, 2], [14, 15], [3, 3, 3]]\n",
            "null\n",
            "6 5\n",
            "2\n",
            "2\n",
            "none\n",
            "bad\n",
            "3\n",
            "3\n",
        ),
    );
}

/// The closure would keep calling the first function.
#[test]
fn a_function_changed_after_a_closure_reads_it_is_refused() -> std::io::Result<()> {
    let source = r"
void main() {
  void Function()? cb;
  void fire() { cb?.call(); }
  fire();
  cb = () { print('cb'); };
  fire();
}";
    let said = refused_errors("dart_changed_function", source)?;
    assert!(said.contains("changing `cb`"), "{said}");
    Ok(())
}
