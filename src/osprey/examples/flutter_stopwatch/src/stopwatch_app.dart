// osprey: namespace=stopwatch
// osprey: module=App

import 'package:flutter/material.dart';

/// Verbatim Flutter Stopwatch App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).

String formatElapsed(int totalSeconds) {
  final mins = intDiv(totalSeconds, 60);
  final secs = satSub(totalSeconds, satMul(mins, 60));
  final secPad = secs < 10 ? '0$secs' : '$secs';
  final minPad = mins < 10 ? '0$mins' : '$mins';
  return '$minPad:$secPad';
}

class StopwatchApp extends StatefulWidget {
  const StopwatchApp({super.key});

  @override
  State<StopwatchApp> createState() => StopwatchAppState();
}

class StopwatchAppState extends State<StopwatchApp> {
  int elapsedSeconds = 0;
  bool running = false;
  List<int> laps = const <int>[];

  void toggleRun() {
    setState(() {
      running = !running;
    });
  }

  void tick() {
    setState(() {
      if (running) {
        elapsedSeconds = satAdd(elapsedSeconds, 1);
      }
    });
  }

  void recordLap() {
    setState(() {
      laps = listAppend(laps, elapsedSeconds);
    });
  }

  void reset() {
    setState(() {
      elapsedSeconds = 0;
      running = false;
      laps = const <int>[];
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = ThemeData.light();
    final scheme = theme.colorScheme;
    final titleStyle = TextStyle(fontSize: 22.0, color: scheme.onPrimary, weight: 700);
    final clockStyle = TextStyle(fontSize: 56.0, color: scheme.primary, weight: 700);
    final infoStyle = TextStyle(fontSize: 15.0, color: scheme.onSurface, weight: 500);
    final runLabel = running ? 'Pause' : 'Start';
    final statusText = running ? 'Running' : 'Stopped';
    final lapCount = listLength(laps);

    return MaterialApp(
      title: 'Flutter Stopwatch',
      theme: theme,
      home: Scaffold(
        appBar: AppBar(
          title: Text('Flutter Stopwatch (Osprey Dart)', style: titleStyle),
          backgroundColor: scheme.primary,
        ),
        body: Center(
          child: Padding(
            padding: EdgeInsets.all(24.0),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Text(statusText, style: infoStyle),
                Text(formatElapsed(elapsedSeconds), style: clockStyle),
                Text('Laps recorded: $lapCount', style: infoStyle),
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    ElevatedButton(onPressed: () { toggleRun(); }, child: Text(runLabel)),
                    ElevatedButton(onPressed: () { tick(); }, child: Text('+1s')),
                    ElevatedButton(onPressed: () { recordLap(); }, child: Text('Lap')),
                    ElevatedButton(onPressed: () { reset(); }, child: Text('Reset')),
                  ],
                ),
              ],
            ),
          ),
        ),
        floatingActionButton: FloatingActionButton(
          tooltip: 'Record Lap',
          child: Icon(Icons.add, size: 24.0),
          onPressed: () { recordLap(); },
        ),
      ),
    );
  }
}

void main() {
  runApp(const StopwatchApp());
}
