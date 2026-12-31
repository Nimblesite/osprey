//! [CI-CODE-RULES] Which Rust files a crate really compiles: the roots that Cargo knows, and what they reach by `mod`.
//! A test in any other file never runs.

use crate::Files;
use std::collections::{BTreeMap, BTreeSet};
use toml::{Table, Value};

/// A `mod name;`, or an `include!("file.rs")`, which hands on to another file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Module {
    /// The modules around it in its own file.
    inside: Vec<String>,
    name: String,
    /// `#[path = "…"]`, from the folder of the file.
    path: Option<String>,
}

impl Module {
    pub(super) fn of(item: &syn::ItemMod, inside: &[String]) -> Self {
        let path = item.attrs.iter().find_map(|attr| match &attr.meta {
            syn::Meta::NameValue(pair) if pair.path.is_ident("path") => written(&pair.value),
            _ => None,
        });
        let (inside, name) = (inside.to_vec(), item.ident.to_string());
        Self { inside, name, path }
    }

    pub(super) fn included(call: &syn::Macro) -> Option<Self> {
        let path = Some(written(&call.parse_body().ok()?)?);
        Some(Self {
            inside: Vec::new(),
            name: String::new(),
            path,
        })
    }

    /// The name that its file has, where that is another one than its own.
    pub(super) fn stem(&self) -> Option<String> {
        let file = self.path.as_deref()?.rsplit('/').next()?;
        Some(file.trim_end_matches(".rs").to_owned())
    }

    /// The files that may hold it, when it stands in `file`, whose own modules are in `folder`.
    fn places(&self, file: &str, folder: &str) -> Vec<String> {
        let inner = std::iter::once(folder).chain(self.inside.iter().map(String::as_str));
        let inner = inner.collect::<Vec<_>>().join("/");
        match &self.path {
            Some(path) if self.inside.is_empty() => {
                vec![resolved(&format!("{}/{path}", parent(file)))]
            }
            Some(path) => vec![resolved(&format!("{inner}/{path}"))],
            None => ["", "/mod"]
                .map(|end| resolved(&format!("{inner}/{}{end}.rs", self.name)))
                .to_vec(),
        }
    }
}

fn written(value: &syn::Expr) -> Option<String> {
    match value {
        syn::Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

fn parent(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The path without its `.` and `..`.
fn resolved(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            own => parts.push(own),
        }
    }
    parts.join("/")
}

/// The `Cargo.toml` of each package, by its folder.
#[derive(Debug, Default)]
pub(crate) struct Crates(BTreeMap<String, Table>);

/// Files by their paths.
type Paths = BTreeSet<String>;

/// A file that Cargo compiles by itself, and whether it runs its tests.
type Root = (String, bool);

impl Crates {
    /// Reads the manifests, each a path and its text. One that can't be read has no roots, so its tests are missed.
    pub(crate) fn read(manifests: &[(String, String)]) -> Self {
        let tables = manifests.iter().map(|(path, text)| {
            let table: Table = text.parse().unwrap_or_default();
            (parent(path).to_owned(), table)
        });
        Self(tables.collect())
    }

    /// The folder of the package that a file belongs to.
    pub(crate) fn of<'a>(&'a self, file: &'a str) -> Option<&'a str> {
        let mut folder = parent(file);
        loop {
            if self.0.contains_key(folder) {
                return Some(folder);
            }
            if folder.is_empty() {
                return None;
            }
            folder = parent(folder);
        }
    }

    /// The files whose tests run, by the package that compiles them; one may take in a file of another's folder.
    /// A file without a package around it has nobody to say so and counts as one.
    pub(crate) fn compiled<'c>(&'c self, files: &Files<'_>) -> BTreeMap<Option<&'c str>, Paths> {
        let alone = files.keys().filter(|file| self.of(file).is_none());
        let alone: Paths = alone.map(|file| (*file).to_owned()).collect();
        let packages = self.0.keys().map(String::as_str);
        packages
            .map(|package| (Some(package), self.reached(package, files)))
            .chain([(None, alone)])
            .collect()
    }

    /// What the roots of a package reach.
    fn reached(&self, package: &str, files: &Files<'_>) -> Paths {
        let own = files.keys().filter(|file| self.of(file) == Some(package));
        let roots = own.filter(|file| self.is_root(package, file));
        let mut open: Vec<(String, String)> = roots
            .map(|file| ((*file).to_owned(), parent(file).to_owned()))
            .collect();
        let mut done = Paths::new();
        while let Some((file, folder)) = open.pop() {
            if let Some(source) = files.get(file.as_str())
                && done.insert(file.clone())
            {
                let modules = source.modules.iter();
                open.extend(modules.flat_map(|one| next(one, &file, &folder)));
            }
        }
        done
    }

    fn is_root(&self, package: &str, file: &str) -> bool {
        let Some(manifest) = self.0.get(package) else {
            return false;
        };
        let own = file
            .strip_prefix(package)
            .unwrap_or(file)
            .trim_start_matches('/');
        let said = named(manifest);
        said.iter()
            .rfind(|(path, _)| path == own)
            .map_or_else(|| found(manifest, own), |(_, runs)| *runs)
    }
}

/// Where `module` of `file` may stand, each with the folder of its own modules.
fn next(module: &Module, file: &str, folder: &str) -> Vec<(String, String)> {
    let places = module.places(file, folder).into_iter();
    let folder = |place: &str| {
        let own = module.path.is_none() && !place.ends_with("/mod.rs");
        let stem = place.trim_end_matches(".rs");
        if own {
            stem.to_owned()
        } else {
            parent(place).to_owned()
        }
    };
    places
        .map(|place| (place.clone(), folder(&place)))
        .collect()
}

/// The kinds of root that a manifest lists, and where Cargo looks for each.
const KINDS: [(&str, &str); 4] = [
    ("test", "tests"),
    ("bin", "src/bin"),
    ("bench", "benches"),
    ("example", "examples"),
];

/// The roots that a manifest names: `[lib]`, and each `[[test]]`, `[[bin]]`, `[[bench]]` and `[[example]]`.
fn named(manifest: &Table) -> Vec<Root> {
    let lib = manifest.get("lib").and_then(Value::as_table).into_iter();
    let lib = lib.map(|one| {
        let own = path_of(one).unwrap_or("src/lib.rs");
        (own.to_owned(), runs(one))
    });
    let listed = KINDS.into_iter().flat_map(|(kind, folder)| {
        let all = manifest.get(kind).and_then(Value::as_array);
        let all = all.into_iter().flatten().filter_map(Value::as_table);
        all.map(move |one| {
            let name = one.get("name").and_then(Value::as_str).unwrap_or_default();
            let usual = || format!("{folder}/{name}.rs");
            (path_of(one).map_or_else(usual, str::to_owned), runs(one))
        })
    });
    lib.chain(listed).collect()
}

fn path_of(root: &Table) -> Option<&str> {
    root.get("path").and_then(Value::as_str)
}

/// Whether Cargo runs the tests of a root: `test = false` and `harness = false` say no.
fn runs(root: &Table) -> bool {
    let on = |key: &str| root.get(key).and_then(Value::as_bool).unwrap_or(true);
    on("test") && on("harness")
}

/// Whether Cargo finds the root by itself, by where it stands.
fn found(manifest: &Table, own: &str) -> bool {
    let package = manifest.get("package").and_then(Value::as_table);
    let looks = |key: &str| package.and_then(|p| p.get(key)?.as_bool()).unwrap_or(true);
    let parts: Vec<&str> = own.split('/').collect();
    match parts.as_slice() {
        ["build.rs"] | ["src", "lib.rs" | "main.rs"] => true,
        ["src", "bin", _] | ["src", "bin", _, "main.rs"] => looks("autobins"),
        ["tests", _] | ["tests", _, "main.rs"] => looks("autotests"),
        ["benches", _] | ["benches", _, "main.rs"] => looks("autobenches"),
        ["examples", _] | ["examples", _, "main.rs"] => looks("autoexamples"),
        _ => false,
    }
}
