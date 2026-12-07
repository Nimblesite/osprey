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

int _countNodes(RenderNode node) {
  return foldList(node.children, 1, (acc, child) => satAdd(acc, _countNodes(child)));
}

void main() {
  runApp(CounterApp(count: 3));
  final mounted = runAppWithSize(rootWidget(), const Size(800.0, 600.0));
  final ops = paintRenderTree(mounted.root);
  final nodes = _countNodes(mounted.root);
  print('kind=${mounted.root.kind} size=${mounted.root.size.width}x${mounted.root.size.height} nodes=$nodes ops=${listLength(ops)}');
}
