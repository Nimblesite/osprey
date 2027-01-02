// osprey: flavor=dart
// A tour of Osprey: effects, enums, pipelines, lists and maps. Press Run, then change a line and run it again.

// Osprey compiles a class whose fields change to an effect, and its instances to that effect's handler.
class Ledger {
  int balance = 0;

  int post(int amount) {
    balance = balance + amount;
    return balance;
  }
}

// The account asks for a line to be shown and an amount to be posted. Its caller decides what both do.
int account(void Function(String) emit, int Function(int) post) {
  emit('open account');
  final afterDeposit = post(100);
  emit('deposit 100  -> balance $afterDeposit');
  final afterDraw = post(-40);
  emit('withdraw 40  -> balance $afterDraw');
  return afterDraw;
}

int realWorld() {
  final ledger = Ledger();
  return account((line) => print('    money $line'), (amount) => ledger.post(amount));
}

int dryRun() => account((line) => print('    test  [dry-run] $line'), (_) => 0);

enum Tier { epic, solid, starter }

Tier tier(int score) => score >= 200 ? Tier.epic : score >= 50 ? Tier.solid : Tier.starter;

String badge(Tier t) => switch (t) {
  Tier.epic => 'EPIC',
  Tier.solid => 'SOLID',
  Tier.starter => 'STARTER',
};

// The sum of the squares of the even numbers below n.
int crunch(int n) => List.generate(n, (i) => i).where((x) => x % 2 == 0).map((x) => x * x).fold(0, (a, b) => a + b);

String collections() {
  final nums = [3, 1, 4, 1];
  final scores = {'epic': 240, 'solid': 80, 'starter': 5};
  return '''list      len ${nums.length}, contains 4 = ${nums.contains(4)}, contains 9 = ${nums.contains(9)}
map       size ${scores.length}, has epic = ${scores.containsKey('epic')}
tiers     ${badge(tier(240))} / ${badge(tier(80))} / ${badge(tier(5))}''';
}

String widths() {
  final who = 'Osprey' + ' on ' + 'WebAssembly';
  return '''wasm width fixes
  $who
  length = ${who.length}
  2 * 1500000000 = ${2 * 1500000000}''';
}

void worlds() {
  print('''OSPREY -> WebAssembly  ::  language tour
======================================
effects  same logic, two worlds
  World A (real ledger):''');
  final real = realWorld();
  print('  World B (mock ledger):');
  final mock = dryRun();
  print('  -> realWorld returned $real, dryRun returned $mock');
}

void main() {
  worlds();
  final crunched = crunch(40);
  print('''--------------------------------------
pipeline  sum even^2 in [1,40) = $crunched  ${badge(tier(crunched))}
${collections()}
--------------------------------------
${widths()}''');
}
