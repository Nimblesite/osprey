//! What a text literal says: escapes, raw texts, texts of several lines and
//! texts inside `${…}` ([FLAVOR-DART-TEXT]). `'\u00e9'` printed `u00e9`. The
//! expected output is Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::assert_flavored_output;
use super::refused_errors;

const WRITTEN: &str = r#"
void main() {
  print('caf\u00e9 \x41 \u{1F600} \u{e9} \uD83D\uDE00 \e \é');
  print('\$ \\ \' \" \x24{x}');
  print('a\tb\u0020c');
  print('caf\u00e9'.length);
  print('\u{1F600}'.length);
  print('a\fb\vc\bd'.length);
  print('\u00e9' == 'é' && '\x41' == 'A');
  print(r'\u00e9 \n');
  final letters = {'\x41': 1, 'é': 2};
  print('${letters['A']} ${letters['\u00e9']}');
  switch ('é') {
    case '\u{e9}':
      print('matched');
    default:
      print('missed');
  }
  print('a' '\x62' "\u0063");
}
"#;

const WRITTEN_PRINTS: &str = "\
café A 😀 é 😀 e é
$ \\ ' \" ${x}
a	b c
4
2
7
true
\\u00e9 \\n
1 2
matched
abc
";

const LINES: &str = r#"
void main() {
  final r = 3;
  print('''
first
  second \x42 $r
''');
  print("""   
no first line""");
  print('''one line''');
  print('''

two'''.length);
  print(r'''
raw \x41 $r''');
  print('''"quoted" 'too' ''');
}
"#;

const LINES_PRINTS: &str = "\
first
  second B 3

no first line
one line
4
raw \\x41 $r
\"quoted\" 'too' 
";

const NESTED: &str = r#"
void main() {
  final r = 1;
  final m = {'}': 1, '{': 2, "'": 3};
  print('${m['}']} ${m['{']} ${m["'"]}');
  print('${'}'} ${r'\}'} ${r}');
  print('${m.length > 1 ? "{${m['{']}" : '}'}');
  print("${'a${'b${1 + 1}'}'}");
}
"#;

const NESTED_PRINTS: &str = "\
1 2 3
} \\} 1
{2
ab2
";

/// A program's name, its text, and what the compiler says of it.
type Refusal = (&'static str, &'static str, &'static str);

const REFUSED: [Refusal; 11] = [
    (
        "nul_unit",
        r"void main() { print('a\u0000b'); }",
        "A text with the character of code 0 is not supported yet",
    ),
    (
        "nul_byte",
        r"void main() { print('\x00'); }",
        "A text with the character of code 0 is not supported yet",
    ),
    (
        "nul_braced",
        r"void main() { print('\u{0}'); }",
        "A text with the character of code 0 is not supported yet",
    ),
    (
        "half",
        r"void main() { print('\uD83D'); }",
        "Half of a character that UTF-16 writes in two parts is not a text here",
    ),
    (
        "second_half",
        r"void main() { print('\uDE00x'); }",
        "Half of a character that UTF-16 writes in two parts is not a text here",
    ),
    (
        "half_then_text",
        r"void main() { print('\uD83Dx'); }",
        "Half of a character that UTF-16 writes in two parts is not a text here",
    ),
    (
        "past_the_last",
        r"void main() { print('\u{110000}'); }",
        "There is no character with this code",
    ),
    (
        "short_unit",
        r"void main() { print('\u12'); }",
        "`\\u` takes 4 hexadecimal digits",
    ),
    (
        "short_byte",
        r"void main() { print('\x4'); }",
        "`\\x` takes 2 hexadecimal digits",
    ),
    (
        "empty_braces",
        r"void main() { print('\u{}'); }",
        "`\\u{` takes 1 to 6 hexadecimal digits and a `}`",
    ),
    (
        "open_braces",
        r"void main() { print('\u{41'); }",
        "`\\u{` takes 1 to 6 hexadecimal digits and a `}`",
    ),
];

/// Every escape is the character it names, wherever a text may stand.
#[test]
fn escapes_name_characters() {
    assert_flavored_output("dart_text_escapes", "dart", WRITTEN, WRITTEN_PRINTS);
}

/// A text of several lines leaves out its first line where that is blank.
#[test]
fn a_text_of_several_lines_starts_on_the_next_one() {
    assert_flavored_output("dart_text_lines", "dart", LINES, LINES_PRINTS);
}

/// Braces and quotes inside `${…}` belong to the texts there.
#[test]
fn a_text_inside_an_interpolation_may_hold_braces() {
    assert_flavored_output("dart_text_nested", "dart", NESTED, NESTED_PRINTS);
}

/// A text that cannot be held is refused, not cut or changed.
#[test]
fn a_code_that_is_no_character_is_refused() -> std::io::Result<()> {
    for (name, source, wanted) in REFUSED {
        let said = refused_errors(&format!("dart_text_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    Ok(())
}
