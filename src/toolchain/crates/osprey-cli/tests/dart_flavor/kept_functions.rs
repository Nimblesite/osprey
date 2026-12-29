//! Changes that function literals make once other code has kept them: it runs
//! them in any order, as often as it likes.
use crate::refused_errors;

/// A program: its name, the body of its `main`, and what refusing it says.
type Kept = (&'static str, &'static str, &'static str);

const ON: &str = "class Box { List<int> items = []; }
final kept = <void Function()>[];
void on(void Function() f) { kept.add(f); }
void go() { for (final f in kept) { f(); } }
final common = Box();
";

/// One literal gives an object the collection that another then changes
/// through it, and the first name is read after that.
const KEPT: [Kept; 5] = [
    ("apart", "final l = [1]; final box = Box(); on(() { box.items.add(1); }); on(() { box.items = l; }); go(); go(); print(l);", "changing `items` here"),
    ("turned", "final l = [1]; final box = Box(); on(() { box.items = l; }); on(() { box.items.add(1); }); go(); print(l);", "changing `items` here"),
    ("common", "final l = [1]; on(() { common.items.add(1); }); on(() { common.items = l; }); go(); go(); print(l);", "may change `items`, and `l` would not see that"),
    ("between", "final box = Box(); on(() { box.items.add(1); }); on(() { final l = [1]; box.items = l; go(); print(l); }); go();", "changing `items` here"),
    ("inside", "final l = [1]; final box = Box(); on(() { on(() { box.items.add(1); }); }); on(() { box.items = l; }); go(); go(); print(l);", "may change `items`, and `l` would not see that"),
];

#[test]
fn a_change_that_a_kept_function_would_lose_is_refused() -> std::io::Result<()> {
    for (name, body, wanted) in KEPT {
        let source = format!("{ON}void main() {{ {body} }}");
        let said = refused_errors(&format!("dart_kept_{name}"), &source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    Ok(())
}
