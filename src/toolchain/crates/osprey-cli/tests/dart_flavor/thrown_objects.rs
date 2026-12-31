//! What a function was given as an `Object` and throws ([FLAVOR-DART-SHOW]):
//! its text was made of its fields. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const SHOWN: &str = r"
class AppError {
  final String msg;
  AppError(this.msg);
  @override
  String toString() => 'E:$msg';
}

void raise(Object e) {
  throw e;
}

void show(void Function() run) {
  try {
    run();
  } catch (x) {
    print('got $x ${x.toString()}');
  }
}

void main() {
  show(() {
    raise('text');
  });
  show(() {
    raise(3);
  });
  show(() {
    raise(2.5);
  });
  show(() {
    raise(true);
  });
  show(() {
    raise(1e300);
  });
  show(() {
    throw AppError('direct');
  });
  try {
    raise(AppError('q'));
  } on AppError catch (x) {
    print(x);
  }
  try {
    raise(AppError('q'));
  } catch (x) {
    print(x is AppError);
  }
}
";

const SHOWN_PRINTS: &str = "\
got text text
got 3 3
got 2.5 2.5
got true true
got 1e+300 1e+300
got E:direct E:direct
E:q
true
";

/// Texts, numbers and booleans say what they are, and a class with its own
/// `toString` does where the program names the class.
#[test]
fn a_thrown_object_shows_its_own_text() {
    assert_flavored_output("dart_thrown_objects", "dart", SHOWN, SHOWN_PRINTS);
}
