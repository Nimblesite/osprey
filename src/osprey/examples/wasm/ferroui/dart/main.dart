// osprey: flavor=dart
// osprey: namespace=counter
// A counter painted by FerroUI: the view is a list of elements, and each click sends a message to `respond`.
import 'names.dart' as Ferro;

// The program starts here: a count from 0, drawn by `view`, and changed by `respond` at each click.
void main() => showInPage(counterApp(0, view, respond));

enum Msg { add, reset }

view(int n) => Ferro.window([Ferro.title('Osprey on FerroUI')], [
  Ferro.stackPanel([Ferro.spacing(12.0), Ferro.margin('24')], [
    Ferro.textBlock([Ferro.text('Clicked $n times')]),
    Ferro.button([Ferro.content('Add one'), Ferro.onClick(Msg.add)], []),
    Ferro.button([Ferro.content('Reset'), Ferro.onClick(Msg.reset)], []),
  ]),
]);

int respond(Msg msg, int n) => switch (msg) {
  Msg.add => n + 1,
  Msg.reset => 0,
};
