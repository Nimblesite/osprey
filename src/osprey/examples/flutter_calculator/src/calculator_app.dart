// osprey: namespace=calc
// osprey: module=App

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Basic Flutter Calculator App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).
/// Pure immutable integer calculator with zero divide-by-zero panics ([FAILURE-EXPLICIT]).

enum CalcOp {
  none,
  add,
  sub,
  mul,
  div,
}

class CalcState {
  final int display;
  final int accumulator;
  final CalcOp pending;
  final bool enteringNew;
  final String errorText;
  const CalcState(this.display, this.accumulator, this.pending, this.enteringNew, this.errorText);
}

sealed class CalcAction {}

class PressDigit extends CalcAction {
  final int digit;
  const PressDigit(this.digit);
}

class PressOp extends CalcAction {
  final CalcOp op;
  const PressOp(this.op);
}

class PressEquals extends CalcAction {
  final int unused;
  const PressEquals(this.unused);
}

class PressClear extends CalcAction {
  final int unused;
  const PressClear(this.unused);
}

CalcState initialCalcState() => CalcState(
  display: 0,
  accumulator: 0,
  pending: CalcOp.none,
  enteringNew: true,
  errorText: '',
);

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

CalcState _applyPending(CalcState state) {
  return switch (state.pending) {
    CalcOp.none => state,
    CalcOp.add => CalcState(
      display: satAdd(state.accumulator, state.display),
      accumulator: satAdd(state.accumulator, state.display),
      pending: CalcOp.none,
      enteringNew: true,
      errorText: '',
    ),
    CalcOp.sub => CalcState(
      display: satSub(state.accumulator, state.display),
      accumulator: satSub(state.accumulator, state.display),
      pending: CalcOp.none,
      enteringNew: true,
      errorText: '',
    ),
    CalcOp.mul => CalcState(
      display: satMul(state.accumulator, state.display),
      accumulator: satMul(state.accumulator, state.display),
      pending: CalcOp.none,
      enteringNew: true,
      errorText: '',
    ),
    CalcOp.div => state.display == 0
      ? CalcState(display: 0, accumulator: 0, pending: CalcOp.none, enteringNew: true, errorText: 'Div by 0')
      : CalcState(
          display: _safeDiv(state.accumulator, state.display),
          accumulator: _safeDiv(state.accumulator, state.display),
          pending: CalcOp.none,
          enteringNew: true,
          errorText: '',
        ),
  };
}

CalcState updateCalc(CalcState state, CalcAction action) {
  return switch (action) {
    PressClear(unused: _) => initialCalcState(),
    PressDigit(digit: final d) => CalcState(
      display: state.enteringNew ? d : satAdd(satMul(state.display, 10), d),
      accumulator: state.accumulator,
      pending: state.pending,
      enteringNew: false,
      errorText: '',
    ),
    PressOp(op: final op) => _startOp(state, op),
    PressEquals(unused: _) => _applyPending(state),
  };
}

CalcState _startOp(CalcState state, CalcOp op) {
  final settled = _applyPending(state);
  return CalcState(
    display: settled.display,
    accumulator: settled.display,
    pending: op,
    enteringNew: true,
    errorText: settled.errorText,
  );
}

Widget<CalcAction> _digitRow(int a, int b, int c, String opLabel, CalcOp op) {
  return Row(
    mainAxisAlignment: mainAxisCenter(),
    crossAxisAlignment: crossAxisCenter(),
    children: [
      ElevatedButton(label: '$a', onPressed: PressDigit(digit: a)),
      ElevatedButton(label: '$b', onPressed: PressDigit(digit: b)),
      ElevatedButton(label: '$c', onPressed: PressDigit(digit: c)),
      ElevatedButton(label: opLabel, onPressed: PressOp(op: op)),
    ],
  );
}

Widget<CalcAction> buildCalcApp(CalcState state) {
  final theme = themeDark();
  final scheme = theme.colorScheme;
  final titleStyle = textStyle(22.0, scheme.onPrimary, 700);
  final displayStyle = textStyle(52.0, scheme.onSurface, 700);
  final shownText = state.errorText == '' ? '${state.display}' : state.errorText;

  return MaterialApp(
    title: 'Flutter Calculator',
    theme: theme,
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Flutter Calculator (Osprey Dart)', style: titleStyle),
        backgroundColor: scheme.primary,
      ),
      body: Center(
        child: Padding(
          padding: edgeInsetsAll(20.0),
          child: Column(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              Text(data: shownText, style: displayStyle),
              _digitRow(7, 8, 9, '/', CalcOp.div),
              _digitRow(4, 5, 6, '*', CalcOp.mul),
              _digitRow(1, 2, 3, '-', CalcOp.sub),
              Row(
                mainAxisAlignment: mainAxisCenter(),
                crossAxisAlignment: crossAxisCenter(),
                children: [
                  ElevatedButton(label: 'C', onPressed: PressClear(unused: 0)),
                  ElevatedButton(label: '0', onPressed: PressDigit(digit: 0)),
                  ElevatedButton(label: '=', onPressed: PressEquals(unused: 0)),
                  ElevatedButton(label: '+', onPressed: PressOp(op: CalcOp.add)),
                ],
              ),
            ],
          ),
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Equals',
        child: Icon(iconName: Icons.check, iconSize: 24.0),
        onPressed: PressEquals(unused: 0),
      ),
    ),
  );
}
