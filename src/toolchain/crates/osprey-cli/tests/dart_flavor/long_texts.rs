//! `length` and `substring` over more than one stretch of a text
//! ([FLAVOR-DART-STRINGS]): plain ones, and ones with other characters late. The
//! expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const LONG: &str = r"
String each(String s) {
  final out = StringBuffer();
  for (var i = s.length - 1; i >= 0; i--) {
    out.write(s.substring(i, i + 1));
  }
  return out.toString();
}

int count(String s, String wanted) {
  var n = 0;
  for (var i = 0; i < s.length; i++) {
    if (s.substring(i, i + 1) == wanted) {
      n++;
    }
  }
  return n;
}

String run(String s, int times) => List.filled(times, s).join();

void cut(String s, int start, int end) {
  try {
    print(s.substring(start, end).length);
  } on RangeError {
    print('$start to $end is out of range');
  }
}

void main() {
  final plain = run('abcdefghij', 130);
  print(plain.length);
  print(count(plain, 'j'));
  print(each(plain).substring(0, 12));
  print(plain.substring(510, 515));
  print(plain.substring(1023, 1026));
  print(plain.substring(1299));
  print('[${plain.substring(1300)}]');
  final late = '${run('x', 600)}é${run('y', 600)}€z';
  print(late.length);
  print(late.substring(598, 603));
  print(late.substring(1200));
  print(count(late, 'y'));
  print(each(late).substring(0, 3));
  final pairs = '${run('x', 511)}😀${run('y', 511)}😀z';
  print(pairs.length);
  print(pairs.substring(509, 515));
  print(pairs.substring(1022));
  print(pairs.substring(513).length);
  cut(plain, 0, 1300);
  cut(plain, 700, 700);
  cut(plain, 5, 4);
  cut(plain, 0, 1301);
  cut(plain, -1, 2);
  cut(plain, 1301, 1301);
}
";

const LONG_PRINTS: &str = "\
1300
130
jihgfedcbaji
abcde
def
j
[]
1203
xxéyy
y€z
600
z€y
1027
xx😀yy
yy😀z
514
1300
0
5 to 4 is out of range
0 to 1301 is out of range
-1 to 2 is out of range
1301 to 1301 is out of range
";

/// Every unit of a long text, both ways, across the first character that is
/// not plain, and every way to ask for units the text does not have.
#[test]
fn a_long_text_is_cut_at_its_own_units() {
    assert_flavored_output("dart_long_texts", "dart", LONG, LONG_PRINTS);
}
