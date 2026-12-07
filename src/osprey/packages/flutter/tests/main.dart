// osprey: flavor=dart

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/material.dart';

/// Verbatim Flutter Material & Widgets smoke test ([FLAVOR-DART-FLUTTER]).

class CounterApp extends StatelessWidget {
  final int count;
  const CounterApp({required this.count});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return MaterialApp(
      title: 'Flutter Demo',
      theme: theme,
      home: Scaffold(
        appBar: AppBar(title: Text('Flutter Demo Home Page')),
        body: Center(
          child: Column(
            children: [
              Card(
                child: Padding(
                  padding: EdgeInsets.all(8.0),
                  child: Text('Count: $count'),
                ),
              ),
              Card(variant: 'filled', child: Text('Filled')),
              Card(variant: 'outlined', child: Text('Outlined')),
              Divider(thickness: 2.0, indent: 8.0, endIndent: 8.0),
              ElevatedButton(onPressed: () {}, child: Text('Press')),
              TextButton(onPressed: null, child: Text('Disabled')),
              ListTile(title: Text('Item'), subtitle: Text('Sub')),
            ],
          ),
        ),
        floatingActionButton: FloatingActionButton(
          onPressed: () {},
          tooltip: 'Increment',
          child: Icon(Icons.add),
        ),
      ),
    );
  }
}

/// A stateful app the tap journey drives through `runApp`.
class TapCounter extends StatefulWidget {
  const TapCounter({super.key});

  @override
  State<TapCounter> createState() => TapCounterState();
}

class TapCounterState extends State<TapCounter> {
  int taps = 0;
  bool armed = true;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Taps',
      home: Scaffold(
        body: Column(
          children: [
            Text('taps=$taps armed=$armed'),
            ElevatedButton(
              onPressed: armed ? () { setState(() { taps = satAdd(taps, 1); }); } : null,
              child: Text('Tap'),
            ),
            TextButton(onPressed: () { setState(() { armed = !armed; }); }, child: Text('Arm')),
          ],
        ),
      ),
    );
  }
}

int _countNodes(RenderNode node) {
  return foldList(node.children, 1, (acc, child) => satAdd(acc, _countNodes(child)));
}

/// The frame `runApp` last painted: its text runs, and where each box sits.
String _frame() {
  final shapes = mapDrawOps(
    frameOps(),
    (x, y, w, h, c, d) => 'box@$x,$y+$w,$h',
    (cx, cy, r, c, d) => 'disc',
    (t, x, y, sz, c, d) => t,
  );
  return foldList(shapes, '', (acc, shape) => '$acc[$shape]');
}

/// One host event: the pointer lifts at `(x, y)` and the app's frame is drawn.
String _tapAt(Widget app, double x, double y) {
  setPointer(true, x, y);
  runApp(app);
  setPointer(false, 0.0, 0.0);
  return _frame();
}

void main() {
  final app = CounterApp(count: 3);
  runApp(app);
  final mounted = runAppWithSize(app, const Size(800.0, 600.0));
  final ops = frameOps();
  final nodes = _countNodes(mounted.root);
  print('kind=${mounted.root.kind} size=${mounted.root.size.width}x${mounted.root.size.height} nodes=$nodes ops=${listLength(ops)}');
  const tapApp = TapCounter();
  setSurface(const Size(393.0, 852.0));
  runApp(tapApp);
  print(_frame());
  // Tap twice, disarm, tap the disabled button, re-arm, tap, then miss everything.
  final journey = [
    _tapAt(tapApp, 30.0, 40.0),
    _tapAt(tapApp, 30.0, 40.0),
    _tapAt(tapApp, 20.0, 75.0),
    _tapAt(tapApp, 30.0, 40.0),
    _tapAt(tapApp, 20.0, 75.0),
    _tapAt(tapApp, 30.0, 40.0),
    _tapAt(tapApp, 300.0, 700.0),
  ];
  print(foldList(journey, '', (acc, shown) => '$acc$shown\n'));
}
