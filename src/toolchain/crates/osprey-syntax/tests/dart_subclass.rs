//! TDD tests for cross-file Dart subclassing, constructor resolution, and
//! Flutter `StatelessWidget`/`StatefulWidget` lowering ([FLAVOR-DART-SUBCLASS]).
use osprey_ast::Stmt;
use osprey_syntax::Parsed;

/// Lower `sources` as one Dart project with no package library identities.
fn parse_dart_project(sources: &[&str]) -> Vec<Parsed> {
    osprey_syntax::parse_dart_library_batch(
        &sources.iter().map(|s| (*s, None)).collect::<Vec<_>>(),
        None,
    )
        .files
}

const ANIMAL_BASE: &str = r"
// osprey: namespace=zoo
// osprey: module=Animal

abstract class Animal {
  final String name;
  const Animal(this.name);
  String speak();
  String describe() => 'Animal($name)';
}
";

const DOG_SUB: &str = r"
// osprey: namespace=zoo
// osprey: module=Dog

import 'animal.dart';

class Dog extends Animal {
  final String breed;
  const Dog(super.name, this.breed);

  @override
  String speak() => '$name barks ($breed)';
}
";

const CAT_SUB: &str = r"
// osprey: namespace=zoo
// osprey: module=Cat

import 'animal.dart';

class Cat extends Animal {
  const Cat(super.name);

  @override
  String speak() => '$name meows';

  @override
  String describe() => 'Cat($name)';
}
";

const ZOO_MAIN: &str = r"
// osprey: namespace=zoo
// osprey: module=Main

import 'animal.dart';
import 'dog.dart';
import 'cat.dart';

void main() {
  final List<Animal> pets = [Dog('Rex', 'Lab'), Cat('Mittens')];
  print(pets);
}
";

const WIDGETS_BASE: &str = r"
// osprey: namespace=ui
// osprey: module=Widgets

class BuildContext {
  final String theme;
  const BuildContext(this.theme);
}

sealed class Widget {}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Stateless extends Widget {
  final String typeName;
  final Widget Function(BuildContext) build;
  const Stateless(this.typeName, this.build);
}

abstract class StatelessWidget extends Widget {
  Widget build(BuildContext context);
}
";

const BOOKS_SCREEN: &str = r"
// osprey: namespace=app
// osprey: module=Books

import 'package:ui/widgets.dart';

class BooksScreen extends StatelessWidget {
  final String title;
  const BooksScreen({required this.title});

  @override
  Widget build(BuildContext context) {
    return Text(title);
  }
}
";

fn has_stmt(stmts: &[Stmt], pred: &dyn Fn(&Stmt) -> bool) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Namespace { body, .. } => has_stmt(body, pred),
        Stmt::Module { body, .. } => body.iter().any(|item| pred(&item.declaration)),
        other => pred(other),
    })
}

#[test]
fn cross_file_abstract_class_and_subclasses_assemble_and_typecheck() -> Result<(), String> {
    let parsed = parse_dart_project(&[ANIMAL_BASE, DOG_SUB, CAT_SUB, ZOO_MAIN]);
    for (idx, file) in parsed.iter().enumerate() {
        assert!(
            file.errors.is_empty(),
            "file {idx} errors: {:?}",
            file.errors
        );
    }
    let animal = parsed.first().ok_or("missing animal file")?;
    let dog = parsed.get(1).ok_or("missing dog file")?;
    let main = parsed.get(3).ok_or("missing main file")?;

    // Base `Animal` emits record type containing field `name` and method fields `speak`, `describe`.
    assert!(has_stmt(&animal.program.statements, &|s| matches!(
        s,
        Stmt::Type { name, variants, .. }
            if name == "Animal"
            && variants.first().is_some_and(|v| {
                v.fields.iter().any(|f| f.name == "name")
                    && v.fields.iter().any(|f| f.name == "speak")
                    && v.fields.iter().any(|f| f.name == "describe")
            })
    )));

    // Subclass `Dog` emits type alias `Dog = Animal`, fields record `Dog_Fields`,
    // method `Dog_speak`, inherited `Dog_describe`, and constructor `Dog_new`.
    assert!(has_stmt(&dog.program.statements, &|s| matches!(
        s,
        Stmt::Type { name, alias: Some(_), .. } if name == "Dog"
    )));
    assert!(has_stmt(&dog.program.statements, &|s| matches!(
        s,
        Stmt::Function { name, .. } if name == "Dog_new"
    )));
    assert!(has_stmt(&dog.program.statements, &|s| matches!(
        s,
        Stmt::Function { name, .. } if name == "Dog_speak"
    )));
    assert!(has_stmt(&dog.program.statements, &|s| matches!(
        s,
        Stmt::Function { name, .. } if name == "Dog_describe"
    )));

    // Main calls `Dog_new` and `Cat_new` for cross-file subclass construction.
    let main_dbg = format!("{:?}", main.program.statements);
    assert!(
        main_dbg.contains("Dog_new") && main_dbg.contains("Cat_new"),
        "expected Dog_new and Cat_new calls in main, got: {main_dbg}"
    );
    Ok(())
}

#[test]
fn cross_file_stateless_widget_lowers_to_widget_stateless_variant() -> Result<(), String> {
    let parsed = parse_dart_project(&[WIDGETS_BASE, BOOKS_SCREEN]);
    for (idx, file) in parsed.iter().enumerate() {
        assert!(
            file.errors.is_empty(),
            "file {idx} errors: {:?}",
            file.errors
        );
    }
    let books = parsed.get(1).ok_or("missing books file")?;

    assert!(has_stmt(&books.program.statements, &|s| matches!(
        s,
        Stmt::Type { name, alias: Some(_), .. } if name == "BooksScreen"
    )));
    assert!(has_stmt(&books.program.statements, &|s| matches!(
        s,
        Stmt::Function { name, .. } if name == "BooksScreen_new"
    )));
    let books_dbg = format!("{:?}", books.program.statements);
    assert!(
        books_dbg.contains("Stateless") && books_dbg.contains("BooksScreen"),
        "expected BooksScreen_new to construct Stateless widget, got: {books_dbg}"
    );
    Ok(())
}

#[test]
fn cross_file_cyclic_inheritance_reports_error_without_panicking() {
    let a = "class A extends B { const A(); }";
    let b = "class B extends A { const B(); }";
    let parsed = parse_dart_project(&[a, b]);
    let has_error = parsed.iter().any(|p| !p.errors.is_empty());
    assert!(
        has_error,
        "expected cycle error for `class A extends B; class B extends A`"
    );
}
