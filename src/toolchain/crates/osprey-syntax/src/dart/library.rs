//! Identity of an unannotated Dart library under a package's lib directory.
use osprey_ast::symbol::mangle;

/// Package name and slash-separated source path relative to its lib directory.
#[derive(Clone, Copy, Debug)]
pub struct DartLibrary<'a> {
    /// Dart package name used by package: imports.
    pub package: &'a str,
    /// Library path, including its .dart suffix.
    pub path: &'a str,
    /// The project assembler expects the entry main at namespace scope.
    pub entry: Option<bool>,
}

impl DartLibrary<'_> {
    pub(super) fn namespace(self) -> String {
        mangle([self.package, self.path])
    }

    /// The name of its file, without the extension.
    pub(super) fn stem(self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or(self.path);
        mangle([file.strip_suffix(".dart").unwrap_or(file)])
    }

    pub(super) fn import(
        self,
        uri: &str,
        has_package: impl FnOnce(&str) -> bool,
    ) -> Result<Option<String>, &'static str> {
        let (package, parts, suffix) = if uri.starts_with("package:") {
            return Self::import_package(uri, |package| {
                package == self.package || has_package(package)
            });
        } else {
            let mut parent: Vec<_> = self.path.split('/').collect();
            let _ = parent.pop();
            (self.package, parent, uri)
        };
        normalize_import(package, parts, suffix)
    }

    /// Resolve a `package:` URI even when the importing file lives outside `lib/`
    /// (for example under `test/` or `integration_test/`).
    pub(super) fn import_package(
        uri: &str,
        has_package: impl FnOnce(&str) -> bool,
    ) -> Result<Option<String>, &'static str> {
        let Some(rest) = uri.strip_prefix("package:") else {
            return Ok(None);
        };
        let Some((package, path)) = rest.split_once('/') else {
            return Err("expected a package name and library path");
        };
        if !has_package(package) {
            return Ok(None);
        }
        normalize_import(package, Vec::new(), path)
    }
}

fn normalize_import<'a>(
    package: &str,
    mut parts: Vec<&'a str>,
    suffix: &'a str,
) -> Result<Option<String>, &'static str> {
    for segment in suffix.split('/') {
        match segment {
            ".." if parts.pop().is_none() => return Err("Dart import escapes the package"),
            "." | ".." => {}
            "" => return Err("empty Dart import path segment"),
            component => parts.push(component),
        }
    }
    Ok(Some(mangle([package, parts.join("/").as_str()])))
}
