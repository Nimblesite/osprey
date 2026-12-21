// osprey: flavor=dart
// osprey: namespace=counter
// osprey: module=Counter
// [FERROUI-WASM] A counter painted by FerroUI, in Dart: the same app as ../ferroui/main.ospml. main.ospml
// is its page glue: it starts FerroUI and hands each event to `answered`.
import 'ferro.dart';

enum Msg { add, reset }

int count = 0;

String label(int n) => 'Clicked $n times';

view(int n) => window([title('Osprey on FerroUI')], [
      stackPanel([spacing(12.0), margin('24')], [
        textBlock([text(label(n))]),
        button([content('Add one'), onClick(Msg.add)], []),
        button([content('Reset'), onClick(Msg.reset)], []),
      ]),
    ]);

int update(Msg msg, int n) => switch (msg) {
      Msg.add => satAdd(n, 1),
      Msg.reset => 0,
    };

int shown() => switch (render(view(count))) {
      Success() => 0,
      _ => 1,
    };

int kept(int next) {
  count = next;
  return shown();
}

// Answers the tag FerroUI delivered (ferro.ospml): tag 0 starts the application; any other tag
// is the event of an element's attribute.
int answered(int tag) {
  if (tag == 0) return shown();
  return switch (messageAt(view(count), tag)) {
    Success(value: final msg) => kept(update(msg, count)),
    _ => 1,
  };
}
