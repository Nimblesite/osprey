// osprey: namespace=calc
// osprey: module=App

import 'package:flutter/material.dart';

/// Verbatim Flutter Calculator App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).
/// Pure integer calculator with zero divide-by-zero panics ([FAILURE-EXPLICIT]).

enum CalcOp {
  none,
  add,
  sub,
  mul,
  div,
}

int _divPos(int rem, int b, int acc) {
  if (rem < b) {
    return acc;
  }
  return _divPos(satSub(rem, b), b, satAdd(acc, 1));
}

int _safeDiv(int a, int b) {
  if (b == 0) {
    return 0;
  }
  final neg = (a < 0) != (b < 0);
  final pa = a < 0 ? satSub(0, a) : a;
  final pb = b < 0 ? satSub(0, b) : b;
  final q = _divPos(pa, pb, 0);
  return neg ? satSub(0, q) : q;
}

class CalcApp extends StatefulWidget {
  const CalcApp({super.key});

  @override
  State<CalcApp> createState() => CalcAppState();
}

class CalcAppState extends State<CalcApp> {
  int display = 0;
  int accumulator = 0;
  CalcOp pending = CalcOp.none;
  bool enteringNew = true;
  String errorText = '';

  void _applyPending() {
    switch (pending) {
      case CalcOp.none:
        return;
      case CalcOp.add:
        display = satAdd(accumulator, display);
        accumulator = display;
        pending = CalcOp.none;
        enteringNew = true;
        errorText = '';
      case CalcOp.sub:
        display = satSub(accumulator, display);
        accumulator = display;
        pending = CalcOp.none;
        enteringNew = true;
        errorText = '';
      case CalcOp.mul:
        display = satMul(accumulator, display);
        accumulator = display;
        pending = CalcOp.none;
        enteringNew = true;
        errorText = '';
      case CalcOp.div:
        if (display == 0) {
          display = 0;
          accumulator = 0;
          pending = CalcOp.none;
          enteringNew = true;
          errorText = 'Div by 0';
        } else {
          display = _safeDiv(accumulator, display);
          accumulator = display;
          pending = CalcOp.none;
          enteringNew = true;
          errorText = '';
        }
    }
  }

  void pressClear() {
    setState(() {
      display = 0;
      accumulator = 0;
      pending = CalcOp.none;
      enteringNew = true;
      errorText = '';
    });
  }

  void pressDigit(int digit) {
    setState(() {
      display = enteringNew ? digit : satAdd(satMul(display, 10), digit);
      enteringNew = false;
      errorText = '';
    });
  }

  void pressOp(CalcOp op) {
    setState(() {
      _applyPending();
      accumulator = display;
      pending = op;
      enteringNew = true;
    });
  }

  void pressEquals() {
    setState(() {
      _applyPending();
    });
  }

  Widget _digitRow(int a, int b, int c, String opLabel, CalcOp op) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        ElevatedButton(onPressed: () { pressDigit(a); }, child: Text('$a')),
        ElevatedButton(onPressed: () { pressDigit(b); }, child: Text('$b')),
        ElevatedButton(onPressed: () { pressDigit(c); }, child: Text('$c')),
        ElevatedButton(onPressed: () { pressOp(op); }, child: Text(opLabel)),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = ThemeData.dark();
    final scheme = theme.colorScheme;
    final titleStyle = TextStyle(fontSize: 22.0, color: scheme.onPrimary, weight: 700);
    final displayStyle = TextStyle(fontSize: 52.0, color: scheme.onSurface, weight: 700);
    final shownText = errorText == '' ? '$display' : errorText;

    return MaterialApp(
      title: 'Flutter Calculator',
      theme: theme,
      home: Scaffold(
        appBar: AppBar(
          title: Text('Flutter Calculator (Osprey Dart)', style: titleStyle),
          backgroundColor: scheme.primary,
        ),
        body: Center(
          child: Padding(
            padding: EdgeInsets.all(20.0),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Text(shownText, style: displayStyle),
                _digitRow(7, 8, 9, '/', CalcOp.div),
                _digitRow(4, 5, 6, '*', CalcOp.mul),
                _digitRow(1, 2, 3, '-', CalcOp.sub),
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    ElevatedButton(onPressed: () { pressClear(); }, child: Text('C')),
                    ElevatedButton(onPressed: () { pressDigit(0); }, child: Text('0')),
                    ElevatedButton(onPressed: () { pressEquals(); }, child: Text('=')),
                    ElevatedButton(onPressed: () { pressOp(CalcOp.add); }, child: Text('+')),
                  ],
                ),
              ],
            ),
          ),
        ),
        floatingActionButton: FloatingActionButton(
          tooltip: 'Equals',
          child: Icon(Icons.check, size: 24.0),
          onPressed: () { pressEquals(); },
        ),
      ),
    );
  }
}

void main() {
  runApp(const CalcApp());
}
