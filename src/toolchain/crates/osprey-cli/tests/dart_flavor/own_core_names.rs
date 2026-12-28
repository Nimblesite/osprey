//! A class's own method wins over what `dart:core` calls by its name
//! ([FLAVOR-DART-CORE], #892).
use super::assert_flavored_output;

const OWN_CORE_NAMES: &str = r"
class Job {
  String log = '';
  void cancel() {
    log = '${log}cancel ';
  }

  void complete(int v) {
    log = '${log}complete$v ';
  }

  void listen(int v) {
    log = '${log}listen$v ';
  }

  String encode(String s) => 'e($s)';
  String decode(String s) => 'd($s)';
  String convert(String s) => 'c($s)';
  int nextInt(int n) => n + 1;
  bool moveNext() => true;
  String trimLeft() => 'tl';
  String replaceFirst(String a, String b) => '$a>$b';
  int lastIndexOf(String a) => 99;
  int indexWhere(int a) => a;
  int cast() => 5;
  int whereType() => 6;
  int then(int v) => v * 2;
  int catchError(int v) => v * 3;
  int compareTo(Job other) => 7;
  int join(int a) => a + 2;
  bool split(String a) => a.isEmpty;
}

class Code {
  final int id;
  const Code(this.id);
  String encode(String s) => 'e$id($s)';
  int nextInt(int n) => n + id;
  void cancel() {
    print('cancelled $id');
  }
}

abstract class Task {
  void cancel();
  int complete(int n);
}

class Upload extends Task {
  final String name;
  Upload(this.name);
  @override
  void cancel() {
    print('stop $name');
  }

  @override
  int complete(int n) => n * 10;
}

void stop(Task task) {
  task.cancel();
  print(task.complete(4));
}

void main() {
  final j = Job();
  j.cancel();
  j.complete(1);
  j.listen(2);
  print(j.log);
  print('${j.encode('x')} ${j.decode('x')} ${j.convert('x')} ${j.nextInt(4)}');
  print('${j.moveNext()} ${j.trimLeft()} ${j.replaceFirst('a', 'b')}');
  print('${j.lastIndexOf('a')} ${j.indexWhere(3)} ${j.cast()} ${j.whereType()}');
  print('${j.then(4)} ${j.catchError(4)} ${j.compareTo(j)}');
  print('${j.join(1)} ${j.split('')}');
  const code = Code(3);
  print('${code.encode('x')} ${code.nextInt(4)}');
  code.cancel();
  stop(Upload('a.txt'));
}
";

/// Methods of concrete, `const` and abstract classes run as declared.
#[test]
fn own_core_names_run_as_in_dart() {
    assert_flavored_output(
        "dart_own_core_names",
        "dart",
        OWN_CORE_NAMES,
        concat!(
            "cancel complete1 listen2 \n",
            "e(x) d(x) c(x) 5\n",
            "true tl a>b\n",
            "99 3 5 6\n",
            "8 12 7\n",
            "3 true\n",
            "e3(x) 7\n",
            "cancelled 3\n",
            "stop a.txt\n",
            "40\n",
        ),
    );
}
