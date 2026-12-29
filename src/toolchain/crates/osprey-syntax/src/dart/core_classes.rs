//! [FLAVOR-DART-CORE-CLASSES] The `dart:core` and `dart:math` classes whose
//! objects change, written in Dart. A program that names one gets it as a
//! library of its own, so two names for one buffer, a buffer in a field and a
//! buffer a function is given all see each other's writes, exactly as for a
//! class the program declares.
use super::ast::{DartArg, DartDecl, DartExpr, DartFile, DartType};
use super::built::method_call;
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use super::private_names::Renames;
use super::show::interpolate;
use crate::Parsed;
use osprey_ast::{Position, Stmt};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// The module the classes are in, as a program would import it.
const URI: &str = "package:dart_core/classes.dart";
const HEADER: &str = "// osprey: namespace=dart_core\n// osprey: module=Classes\n";

/// Where the library's lines start: past every line of a program, as the
/// checker tells what it learns about two places apart by where they are.
const FIRST_LINE: u32 = 1 << 24;

/// The class whose methods are given the text of what they write.
const BUFFER: &str = "StringBuffer";

/// Each class with its source, which is the only one here a program can name.
const CLASSES: [(&str, &str); 2] = [(BUFFER, STRING_BUFFER), ("Random", RANDOM)];

/// What is written arrives as text ([`Lowerer::written_text`]): an `Object`
/// parameter would lose the class of the object it is given.
const STRING_BUFFER: &str = r"
class StringBuffer {
  String _content;
  StringBuffer([String content = '']) : _content = content;
  int get length => _content.length;
  bool get isEmpty => _content.isEmpty;
  bool get isNotEmpty => _content.isNotEmpty;
  void write(String text) { _content = _content + text; }
  void writeln([String text = '']) { _content = _content + text + '\n'; }
  void writeCharCode(int code) { _content = _content + String.fromCharCode(code); }
  void clear() { _content = ''; }
  @override
  String toString() => _content;
}
";

/// The generator of POSIX `drand48`. Dart promises the same numbers for the
/// same seed in one version of its SDK only, not these ones in particular.
const RANDOM: &str = r"
class Random {
  int _state;
  Random([int? seed]) : _state = ((seed ?? dartRandomSeed()) ^ 0x5DEECE66D) & 0xFFFFFFFFFFFF;
  int _bits(int count) {
    _state = (_state * 0x5DEECE66D + 0xB) & 0xFFFFFFFFFFFF;
    return _state >> (48 - count);
  }
  int nextInt(int max) {
    if (max < 1 || max > 4294967296) {
      throw RangeError.range(max, 1, 4294967296, 'max', 'Must be positive and <= 2^32');
    }
    var width = 0;
    while ((1 << width) < max) { width = width + 1; }
    var drawn = _bits(width);
    while (drawn >= max) { drawn = _bits(width); }
    return drawn;
  }
  bool nextBool() => _bits(1) == 1;
  double nextDouble() => (_bits(26) * 134217728 + _bits(27)) / 9007199254740992.0;
}
";

/// Adds the library of the core classes `files` name and none of them
/// declares, imported by each file that names one. Whether there is one.
pub(super) fn add_core_classes(files: &mut Vec<SyntaxFile>) -> bool {
    let named: Vec<BTreeSet<String>> = files.iter().map(names).collect();
    let used = |class: &str| named.iter().any(|names| names.contains(class));
    let wanted: Vec<(&str, &str)> = CLASSES
        .into_iter()
        .filter(|(class, _)| used(class) && !declares(files, class))
        .collect();
    if wanted.is_empty() {
        return false;
    }
    let sources = wanted.iter().map(|(_, source)| *source);
    let source: String = std::iter::once(HEADER).chain(sources).collect();
    let mut lexed = super::lexer::lex(&source);
    for token in &mut lexed.tokens {
        token.pos.line = token.pos.line.saturating_add(FIRST_LINE);
    }
    let parsed = super::parser::parse_tokens(lexed.tokens, Renames::default());
    debug_assert!(
        parsed.errors.is_empty(),
        "core class errors: {:?}",
        parsed.errors
    );
    for (file, names) in files.iter_mut().zip(&named) {
        if let Some((file, _)) = file
            && wanted.iter().any(|(class, _)| names.contains(*class))
        {
            file.decls.push(DartDecl::Import {
                uri: URI.to_owned(),
                alias: None,
                show: Vec::new(),
                pos: Position::default(),
            });
        }
    }
    files.push(Some((parsed.file, lexed.comments)));
    true
}

fn names(file: &SyntaxFile) -> BTreeSet<String> {
    let decls = file.iter().flat_map(|(file, _)| &file.decls);
    decls.flat_map(super::reachability::identifiers).collect()
}

fn declares(files: &[SyntaxFile], class: &str) -> bool {
    let decls = |file: &DartFile| {
        file.decls
            .iter()
            .any(|decl| matches!(decl, DartDecl::Class(own) if own.name == class))
    };
    files.iter().flatten().any(|(file, _)| decls(file))
}

/// Moves the program of the core classes, the last of `lowered`, into the
/// first, so that the batch has a program for each input and no other.
pub(super) fn fold_into_first(lowered: &mut Vec<Parsed>) {
    let Some(library) = lowered.pop() else {
        return;
    };
    if let Some(first) = lowered.first_mut() {
        first.program.statements.extend(library.program.statements);
        first.errors.extend(library.errors);
    }
}

impl Lowerer<'_> {
    /// `buffer.method(args)` as the write of one text it is, for a call that
    /// writes something else: `sb.write(3)` is `sb.write('$3')`.
    pub(super) fn written_text(
        &self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
    ) -> Option<(&'static str, Vec<DartArg>)> {
        let [first, rest @ ..] = args else {
            return None;
        };
        self.is_core_buffer(target).then_some(())?;
        let value = first.value.clone();
        let (method, text) = match (method, rest) {
            ("write" | "writeln", []) if is_text(&value) => return None,
            ("write", []) => ("write", interpolate(value)),
            ("writeln", []) => ("writeln", interpolate(value)),
            ("writeAll", [] | [_]) => {
                let separator = rest.iter().map(|arg| arg.value.clone()).collect();
                ("write", method_call(value, "join", separator))
            }
            _ => return None,
        };
        let text = DartArg {
            name: None,
            value: text,
        };
        Some((method, vec![text]))
    }

    /// Whether `target` is a `StringBuffer`, and not one the program declares.
    fn is_core_buffer(&self, target: &DartExpr) -> bool {
        let ty = self.expression_type_hint(target);
        let named = ty.is_some_and(
            |ty| matches!(ty.non_nullable(), DartType::Named { name, .. } if name == BUFFER),
        );
        let home = self
            .project
            .and_then(|project| project.class_modules.get(BUFFER));
        named && home.is_some_and(|(namespace, _)| namespace == super::BUNDLED_NAMESPACE)
    }
}

fn is_text(value: &DartExpr) -> bool {
    matches!(value, DartExpr::Str(_) | DartExpr::Interpolated(_))
}

/// Emit `dart_core::Core` once into the batch so every Dart library can import it.
pub(super) fn install_core_lib(outputs: &mut [Parsed]) {
    /// Each file of a project is parsed by itself too, and this is the same for all.
    static CORE: LazyLock<Vec<Stmt>> = LazyLock::new(core_lib);
    let Some(first) = outputs.first_mut() else {
        return;
    };
    first.program.statements.extend(CORE.iter().cloned());
}

fn core_lib() -> Vec<Stmt> {
    let source = format!(
        "{}{}{}{}}}\n",
        super::core_lib::CORE_LIB_SOURCE,
        super::core_errors::core_errors_source(),
        super::error_factories::FACTORIES_SOURCE,
        super::core_strings::STRINGS_SOURCE
    );
    let mut parsed = crate::parse_program_with_flavor(&source, crate::Flavor::Default);
    super::core_errors::tag_core_errors(&mut parsed.program.statements);
    debug_assert!(
        parsed.errors.is_empty(),
        "dart_core::Core parse errors: {:?}",
        parsed.errors
    );
    parsed.program.statements
}
