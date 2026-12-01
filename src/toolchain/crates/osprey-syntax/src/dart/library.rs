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

    pub(super) fn import(
        self,
        uri: &str,
        has_package: impl FnOnce(&str) -> bool,
    ) -> Result<Option<String>, &'static str> {
        let (package, mut parts, suffix) = if let Some(rest) = uri.strip_prefix("package:") {
            let Some((package, path)) = rest.split_once('/') else {
                return Err("expected a package name and library path");
            };
            if package != self.package && !has_package(package) {
                return Ok(None);
            }
            (package, Vec::new(), path)
        } else {
            let mut parent: Vec<_> = self.path.split('/').collect();
            let _ = parent.pop();
            (self.package, parent, uri)
        };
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
}
