// osprey: namespace=stopwatch
// osprey: module=App

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Basic Flutter Stopwatch App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).

class StopwatchState {
  final int elapsedSeconds;
  final bool running;
  final List<int> laps;
  const StopwatchState(this.elapsedSeconds, this.running, this.laps);
}

enum StopwatchAction {
  toggleRun,
  tick,
  lap,
  reset,
}

StopwatchState initialStopwatchState() => StopwatchState(
  elapsedSeconds: 0,
  running: false,
  laps: [],
);

StopwatchState updateStopwatch(StopwatchState state, StopwatchAction action) {
  return switch (action) {
    StopwatchAction.toggleRun => StopwatchState(
      elapsedSeconds: state.elapsedSeconds,
      running: !state.running,
      laps: state.laps,
    ),
    StopwatchAction.tick => StopwatchState(
      elapsedSeconds: state.running ? satAdd(state.elapsedSeconds, 1) : state.elapsedSeconds,
      running: state.running,
      laps: state.laps,
    ),
    StopwatchAction.lap => StopwatchState(
      elapsedSeconds: state.elapsedSeconds,
      running: state.running,
      laps: listAppend(state.laps, state.elapsedSeconds),
    ),
    StopwatchAction.reset => initialStopwatchState(),
  };
}

String formatElapsed(int totalSeconds) {
  final mins = intDiv(totalSeconds, 60);
  final secs = satSub(totalSeconds, satMul(mins, 60));
  final secPad = secs < 10 ? '0$secs' : '$secs';
  final minPad = mins < 10 ? '0$mins' : '$mins';
  return '$minPad:$secPad';
}

Widget<StopwatchAction> buildStopwatchApp(StopwatchState state) {
  final theme = themeLight();
  final scheme = theme.colorScheme;
  final titleStyle = textStyle(22.0, scheme.onPrimary, 700);
  final clockStyle = textStyle(56.0, scheme.primary, 700);
  final infoStyle = textStyle(15.0, scheme.onSurface, 500);
  final runLabel = state.running ? 'Pause' : 'Start';
  final statusText = state.running ? 'Running' : 'Stopped';
  final lapCount = length(state.laps);

  return MaterialApp(
    title: 'Flutter Stopwatch',
    theme: theme,
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Flutter Stopwatch (Osprey Dart)', style: titleStyle),
        backgroundColor: scheme.primary,
      ),
      body: Center(
        child: Padding(
          padding: edgeInsetsAll(24.0),
          child: Column(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              Text(data: statusText, style: infoStyle),
              Text(data: formatElapsed(state.elapsedSeconds), style: clockStyle),
              Text(data: 'Laps recorded: $lapCount', style: infoStyle),
              Row(
                mainAxisAlignment: mainAxisCenter(),
                crossAxisAlignment: crossAxisCenter(),
                children: [
                  ElevatedButton(label: runLabel, onPressed: StopwatchAction.toggleRun),
                  ElevatedButton(label: '+1s', onPressed: StopwatchAction.tick),
                  ElevatedButton(label: 'Lap', onPressed: StopwatchAction.lap),
                  ElevatedButton(label: 'Reset', onPressed: StopwatchAction.reset),
                ],
              ),
            ],
          ),
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Record Lap',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: StopwatchAction.lap,
      ),
    ),
  );
}
