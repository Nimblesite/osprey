//! A `DaemonToken` comes from `main` alone. [ERR-MODEL-GAPS-DAEMON]
use super::{accepted, refused};
use osprey_syntax::Flavor::{Default, Ml, Python, TypeScript};

const EXTERN: &str = "An `extern` cannot take or return a `DaemonToken`";
const MISMATCH: &str = "do not match";
const ANY: &str = "`any`";

/// Programs that try to hold a token `main` never gave them.
const FORGERIES: &[(&str, &str, &[&str])] = &[
    ("a number", "fn main() = {\n let q = spawnDaemon(0) 5\n print(\"${await(q)}\")\n}", &[MISMATCH]),
    ("an annotated number", "fn main() = {\n let t: DaemonToken = 1\n print(\"x\")\n}", &[MISMATCH]),
    ("a function's argument", "fn go(d) = {\n let q = spawnDaemon(d) 5\n await(q)\n}\nfn main() = print(\"${go(1)}\")", &[MISMATCH]),
    ("a function", "fn go(d) = {\n let q = spawnDaemon(d) 5\n await(q)\n}\nfn main() = print(\"${go(go)}\")", &[MISMATCH]),
    ("an identity function", "fn same<T>(x: T) -> T = x\nfn main() = {\n let t: DaemonToken = same(3)\n print(\"x\")\n}", &[MISMATCH]),
    ("a record field", "type R = { d: DaemonToken }\nfn main() = {\n let r = R { d: 1 }\n print(\"x\")\n}", &[MISMATCH]),
    ("a structural field", "fn main() = {\n match { d: 1 } {\n { d } => { let q = spawnDaemon(d) 5\n print(\"${await(q)}\") }\n }\n}", &[MISMATCH]),
    ("an operation's answer", "effect T { get: fn() -> DaemonToken }\nfn main() = {\n handle T { get => 3 }\n let q = spawnDaemon(perform T.get()) 5\n print(\"${await(q)}\")\n}", &[MISMATCH]),
    ("a resumed answer", "effect T { control get: fn() -> DaemonToken }\nfn main() = {\n handle T { get => resume(3) }\n let t = perform T.get()\n print(\"x\")\n}", &[MISMATCH]),
    ("a call of main", "fn main(d: DaemonToken) = print(\"x\")\nfn other() = main(3)", &[MISMATCH]),
    ("an erased value", "fn go(d: any) = {\n let q = spawnDaemon(d) 5\n await(q)\n}\nfn main() = print(\"${go(1)}\")", &[ANY]),
    ("a type test", "fn f(x: any) = match x {\n t: DaemonToken => 1\n _ => 0\n}\nfn main() = print(\"${f(3)}\")", &["cannot test for type `DaemonToken`"]),
    ("a constructor", "fn main() = {\n let t = DaemonToken()\n print(\"x\")\n}", &["`DaemonToken` is not defined here"]),
    ("a type of that name", "type DaemonToken = { a: int }\nfn main() = print(\"x\")", &["`DaemonToken` is a built-in type"]),
    ("a second parameter of main", "fn main(a: int, d: DaemonToken) = print(\"x\")", &["`main` takes no parameters, or exactly one"]),
    ("another parameter of main", "fn main(d: List<DaemonToken>) = print(\"x\")", &["`main` takes no parameters, or exactly one"]),
    ("C returns one", "extern fn forge() -> DaemonToken ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a list of them", "extern fn forge() -> List<DaemonToken> ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C may return one", "extern fn forge() -> Result<DaemonToken, string> ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a pointer to one", "extern fn forge() -> Ptr<DaemonToken> ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C passes one to a callback", "extern fn forge(f: fn(DaemonToken) -> int) -> int ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a function giving one", "extern fn forge() -> fn() -> DaemonToken ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a record of one", "type Tok = { d: DaemonToken }\nextern fn forge() -> Tok ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a case of one, two types down", "type Tok = { d: DaemonToken }\ntype U = A { t: Tok } | B\nextern fn forge() -> List<U> ![]\nfn main() = print(\"x\")", &[EXTERN]),
    ("C returns a generic record of one", "type P<T> = { d: T }\nextern fn forge() -> P<DaemonToken> ![]\nfn main() = print(\"x\")", &[EXTERN]),
("C returns anything", "extern fn forge() -> any ![]\nfn main() = {\n let t: DaemonToken = forge()\n print(\"x\")\n}", &[ANY]),
];

#[test]
fn nothing_but_main_gives_a_token() {
    for (name, source, reasons) in FORGERIES {
        refused(name, Default, source, reasons);
    }
}

/// The token `main` got may travel; it is the same token.
#[test]
fn a_token_from_main_may_be_passed_on() {
    let worker = "let q = spawnDaemon(d) 5\n print(\"${await(q)}\")";
    for (name, source) in [
        ("directly", format!("fn main(d: DaemonToken) = {{\n {worker}\n}}")),
        ("to a function", format!("fn go(d) = {{\n {worker}\n}}\nfn main(d: DaemonToken) = go(d)")),
        ("in a record", format!("type R = {{ d: DaemonToken }}\nfn go(r: R) = {{\n let d = r.d\n {worker}\n}}\nfn main(d: DaemonToken) = go(R {{ d: d }})")),
        ("no token at all", "fn main() = {\n let q = spawn(deadline: 100) 5\n print(\"${await(q) ?: 0}\")\n}".to_owned()),
    ] {
        accepted(name, Default, &source);
    }
}

#[test]
fn the_other_flavors_cannot_forge_a_token() {
    for (flavor, source, reasons) in [
        (
            Ml,
            "// osprey: flavor=ml\nextern forge -> DaemonToken\n",
            &[EXTERN],
        ),
        (
            Python,
            "# osprey: flavor=python\n@extern\ndef forge() -> DaemonToken: ...\n",
            &[EXTERN],
        ),
        (
            TypeScript,
            "// osprey: flavor=typescript\nconst token: DaemonToken = 3;\n",
            &[MISMATCH],
        ),
    ] {
        refused(source, flavor, source, reasons);
    }
}
