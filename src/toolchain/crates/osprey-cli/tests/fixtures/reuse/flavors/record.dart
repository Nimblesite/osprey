// [MEM-REUSE-RECORD] Dart twin of record.osp: one step replaces an object.
// Run as `record <variant> <steps>`.
class State {
  final int count;
  final int total;
  const State(this.count, this.total);
}

State bump(State s) => State(s.count + 1, s.total);

State named(State s, int n) => n == 0 ? s : named(bump(s), n - 1);

int shared(State s, int n, int seen) {
  if (n == 0) return seen + s.count;
  final before = s;
  final after = bump(s);
  return shared(after, n - 1, seen + after.count - before.count);
}

void main() {
  final given = args();
  final variant = given[0];
  final steps = int.parse(given[1]);
  final start = State(0, 7);
  if (variant == 'named') {
    final end = named(start, steps);
    print('${end.count} ${end.total}');
  } else if (variant == 'shared') {
    print(shared(start, steps, 0));
  } else {
    print('unknown variant');
  }
}
