// osprey: flavor=dart
// End-to-end execution test for Flutter `State<T>` + `setState(VoidCallback)`
// lowered onto Osprey algebraic effects ([FLAVOR-DART-STATE]).

class Counter {
  final String title;
  const Counter({required this.title});
}

class _CounterState extends State<Counter> {
  int _counter = 0;
  bool _dark = false;

  void _increment() {
    setState(() {
      _counter = satAdd(_counter, 1);
    });
  }

  void _addFiveAndToggle() {
    setState(() {
      _counter = satAdd(_counter, 5);
      _dark = !_dark;
    });
  }

  String describe() {
    return '${widget.title}:$_counter:$_dark';
  }
}

void _press(void Function() onPressed) {
  onPressed();
}

void main() {
  final w = Counter(title: 'Demo');
  final out = _CounterState_run(w, () {
    final d0 = _CounterState_isDirty();
    final s0 = describe();
    _press(_increment);
    final d1 = _CounterState_isDirty();
    final s1 = describe();
    _press(_increment);
    _press(_addFiveAndToggle);
    final s2 = describe();
    return '$d0|$s0|$d1|$s1|$s2';
  });
  print(out);
}
