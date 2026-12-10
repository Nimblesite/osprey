// osprey: namespace=todo
// osprey: module=App

import 'package:flutter/material.dart';

/// Verbatim Flutter Todo App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).

enum TodoFilter {
  all,
  active,
  done,
}

class TodoItem {
  final int id;
  final String title;
  final bool completed;
  const TodoItem({required this.id, required this.title, required this.completed});
}

List<TodoItem> _initialTodos() {
  return [
    TodoItem(id: 1, title: 'Port Dart flavor', completed: true),
    TodoItem(id: 2, title: 'Port Flutter widgets', completed: true),
    TodoItem(id: 3, title: 'Ship iOS app', completed: false),
  ];
}

class TodoApp extends StatefulWidget {
  const TodoApp({super.key});

  @override
  State<TodoApp> createState() => TodoAppState();
}

class TodoAppState extends State<TodoApp> {
  List<TodoItem> items = _initialTodos();
  int nextId = 4;
  TodoFilter filter = TodoFilter.all;
  bool darkMode = false;

  void toggleTodo(int targetId) {
    setState(() {
      items = mapList(items, (item) {
        if (item.id == targetId) {
          return TodoItem(id: item.id, title: item.title, completed: !item.completed);
        }
        return item;
      });
    });
  }

  void addPresetTodo() {
    setState(() {
      items = listAppend(
        items,
        TodoItem(id: nextId, title: 'Task #$nextId', completed: false),
      );
      nextId = satAdd(nextId, 1);
    });
  }

  void setFilter(TodoFilter next) {
    setState(() {
      filter = next;
    });
  }

  void clearCompleted() {
    setState(() {
      items = filterList(items, (item) => !item.completed);
    });
  }

  void toggleTheme() {
    setState(() {
      darkMode = !darkMode;
    });
  }

  List<TodoItem> _visibleTodos() {
    return switch (filter) {
      TodoFilter.all => items,
      TodoFilter.active => filterList(items, (item) => !item.completed),
      TodoFilter.done => filterList(items, (item) => item.completed),
    };
  }

  @override
  Widget build(BuildContext context) {
    final theme = darkMode ? ThemeData.dark() : ThemeData.light();
    final scheme = theme.colorScheme;
    final titleStyle = TextStyle(fontSize: 22.0, color: scheme.onPrimary, weight: 700);
    final summaryStyle = TextStyle(fontSize: 15.0, color: scheme.onSurface, weight: 500);
    final visible = _visibleTodos();
    final remaining = listLength(filterList(items, (item) => !item.completed));
    final rows = mapList(visible, (item) {
      final mark = item.completed ? '[x] ' : '[ ] ';
      final itemId = item.id;
      return ElevatedButton(
        onPressed: () { toggleTodo(itemId); },
        child: Text('$mark${item.title}'),
      );
    });

    return MaterialApp(
      title: 'Flutter Todos',
      theme: theme,
      home: Scaffold(
        appBar: AppBar(
          title: Text('Flutter Todos (Osprey Dart)', style: titleStyle),
          backgroundColor: scheme.primary,
        ),
        body: Center(
          child: Padding(
            padding: EdgeInsets.all(20.0),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.start,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Text('$remaining items left (${listLength(visible)} shown)', style: summaryStyle),
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    ElevatedButton(onPressed: () { setFilter(TodoFilter.all); }, child: Text('All')),
                    ElevatedButton(onPressed: () { setFilter(TodoFilter.active); }, child: Text('Active')),
                    ElevatedButton(onPressed: () { setFilter(TodoFilter.done); }, child: Text('Done')),
                  ],
                ),
                Column(
                  mainAxisAlignment: MainAxisAlignment.start,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: rows,
                ),
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    ElevatedButton(onPressed: () { clearCompleted(); }, child: Text('Clear Done')),
                    ElevatedButton(onPressed: () { toggleTheme(); }, child: Text('Theme')),
                  ],
                ),
              ],
            ),
          ),
        ),
        floatingActionButton: FloatingActionButton(
          tooltip: 'Add Todo',
          child: Icon(Icons.add, size: 24.0),
          onPressed: () { addPresetTodo(); },
        ),
      ),
    );
  }
}

void main() {
  runApp(const TodoApp());
}
