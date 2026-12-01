// osprey: namespace=todo
// osprey: module=App

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Basic Flutter Todo App in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).

enum TodoFilter {
  all,
  active,
  done,
}

class TodoItem {
  final int id;
  final String title;
  final bool completed;
  const TodoItem(this.id, this.title, this.completed);
}

class TodoState {
  final List<TodoItem> items;
  final int nextId;
  final TodoFilter filter;
  final bool darkMode;
  const TodoState(this.items, this.nextId, this.filter, this.darkMode);
}

sealed class TodoAction {}

class ToggleTodo extends TodoAction {
  final int id;
  const ToggleTodo(this.id);
}

class AddPresetTodo extends TodoAction {
  final int unused;
  const AddPresetTodo(this.unused);
}

class SetFilter extends TodoAction {
  final TodoFilter filter;
  const SetFilter(this.filter);
}

class ClearCompleted extends TodoAction {
  final int unused;
  const ClearCompleted(this.unused);
}

class ToggleTodoTheme extends TodoAction {
  final int unused;
  const ToggleTodoTheme(this.unused);
}

TodoState initialTodoState() {
  return TodoState(
    items: [
      TodoItem(id: 1, title: 'Port Dart flavor', completed: true),
      TodoItem(id: 2, title: 'Port Flutter widgets', completed: true),
      TodoItem(id: 3, title: 'Ship iOS app', completed: false),
    ],
    nextId: 4,
    filter: TodoFilter.all,
    darkMode: false,
  );
}

TodoState updateTodo(TodoState state, TodoAction action) {
  return switch (action) {
    ToggleTodo(id: final targetId) => TodoState(
      items: mapList(state.items, (item) {
        if (item.id == targetId) {
          return TodoItem(id: item.id, title: item.title, completed: !item.completed);
        }
        return item;
      }),
      nextId: state.nextId,
      filter: state.filter,
      darkMode: state.darkMode,
    ),
    AddPresetTodo(unused: _) => TodoState(
      items: listAppend(
        state.items,
        TodoItem(id: state.nextId, title: 'Task #${state.nextId}', completed: false),
      ),
      nextId: satAdd(state.nextId, 1),
      filter: state.filter,
      darkMode: state.darkMode,
    ),
    SetFilter(filter: final f) => TodoState(
      items: state.items,
      nextId: state.nextId,
      filter: f,
      darkMode: state.darkMode,
    ),
    ClearCompleted(unused: _) => TodoState(
      items: filterList(state.items, (item) => !item.completed),
      nextId: state.nextId,
      filter: state.filter,
      darkMode: state.darkMode,
    ),
    ToggleTodoTheme(unused: _) => TodoState(
      items: state.items,
      nextId: state.nextId,
      filter: state.filter,
      darkMode: !state.darkMode,
    ),
  };
}

List<TodoItem> visibleTodos(TodoState state) {
  return switch (state.filter) {
    TodoFilter.all => state.items,
    TodoFilter.active => filterList(state.items, (item) => !item.completed),
    TodoFilter.done => filterList(state.items, (item) => item.completed),
  };
}

int remainingCount(TodoState state) {
  return length(filterList(state.items, (item) => !item.completed));
}

Widget<TodoAction> buildTodoApp(TodoState state) {
  final theme = state.darkMode ? themeDark() : themeLight();
  final scheme = theme.colorScheme;
  final titleStyle = textStyle(22.0, scheme.onPrimary, 700);
  final summaryStyle = textStyle(15.0, scheme.onSurface, 500);
  final visible = visibleTodos(state);
  final remaining = remainingCount(state);
  final rows = mapList(visible, (item) {
    final mark = item.completed ? '[x] ' : '[ ] ';
    return ElevatedButton(
      label: '${mark}${item.title}',
      onPressed: ToggleTodo(id: item.id),
    );
  });

  return MaterialApp(
    title: 'Flutter Todos',
    theme: theme,
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Flutter Todos (Osprey Dart)', style: titleStyle),
        backgroundColor: scheme.primary,
      ),
      body: Center(
        child: Padding(
          padding: edgeInsetsAll(20.0),
          child: Column(
            mainAxisAlignment: mainAxisStart(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              Text(data: '$remaining items left (${length(visible)} shown)', style: summaryStyle),
              Row(
                mainAxisAlignment: mainAxisCenter(),
                crossAxisAlignment: crossAxisCenter(),
                children: [
                  ElevatedButton(label: 'All', onPressed: SetFilter(filter: TodoFilter.all)),
                  ElevatedButton(label: 'Active', onPressed: SetFilter(filter: TodoFilter.active)),
                  ElevatedButton(label: 'Done', onPressed: SetFilter(filter: TodoFilter.done)),
                ],
              ),
              Column(
                mainAxisAlignment: mainAxisStart(),
                crossAxisAlignment: crossAxisCenter(),
                children: rows,
              ),
              Row(
                mainAxisAlignment: mainAxisCenter(),
                crossAxisAlignment: crossAxisCenter(),
                children: [
                  ElevatedButton(label: 'Clear Done', onPressed: ClearCompleted(unused: 0)),
                  ElevatedButton(label: 'Theme', onPressed: ToggleTodoTheme(unused: 0)),
                ],
              ),
            ],
          ),
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Add Todo',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: AddPresetTodo(unused: 0),
      ),
    ),
  );
}
