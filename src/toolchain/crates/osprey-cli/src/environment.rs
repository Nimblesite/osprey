//! The one place osprey-cli reads the toolchain variables its tests override.
//! Tests never mutate the process environment (unsound while other threads read
//! it); they overlay values here instead, and every reader sees the overlay
//! first. [LINTS-MEMORY-SAFETY]

use std::ffi::OsString;

/// The variable `name`, as the process (or, under test, the overlay) holds it.
pub(crate) fn var_os(name: &str) -> Option<OsString> {
    #[cfg(test)]
    if let Some(value) = overlay::get(name) {
        return Some(value);
    }
    std::env::var_os(name)
}

/// The variable `name` as UTF-8, or nothing when it is unset or not UTF-8.
pub(crate) fn var(name: &str) -> Option<String> {
    var_os(name).and_then(|value| value.into_string().ok())
}

/// Test-only per-variable overrides, restored when their guard drops.
#[cfg(test)]
pub(crate) mod overlay {
    use std::collections::HashMap;
    use std::ffi::{OsStr, OsString};
    use std::sync::{Mutex, PoisonError};

    /// Overridden variables and the values they read as.
    static OVERLAY: Mutex<Option<HashMap<String, OsString>>> = Mutex::new(None);

    /// The overlay's value for `name`, when it overrides it.
    pub(super) fn get(name: &str) -> Option<OsString> {
        OVERLAY
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|vars| vars.get(name).cloned())
    }

    /// Override `name` with `value` (or lift its override), returning the
    /// override it replaced.
    fn replace(name: &str, value: Option<OsString>) -> Option<OsString> {
        let mut overlay = OVERLAY.lock().unwrap_or_else(PoisonError::into_inner);
        let vars = overlay.get_or_insert_with(HashMap::new);
        let previous = match value {
            Some(value) => vars.insert(name.to_owned(), value),
            None => vars.remove(name),
        };
        drop(overlay);
        previous
    }

    /// One overridden variable; dropping it restores the previous override.
    #[derive(Debug)]
    pub(crate) struct Var {
        /// The overridden variable.
        name: String,
        /// The override this one replaced.
        previous: Option<OsString>,
    }

    impl Var {
        /// Read `name` as `value` until the guard drops.
        pub(crate) fn set(name: &str, value: impl AsRef<OsStr>) -> Self {
            let previous = replace(name, Some(value.as_ref().to_owned()));
            Self {
                name: name.to_owned(),
                previous,
            }
        }

        /// Read `name` as `value` from now on, keeping the original restore point.
        pub(crate) fn change(&self, value: impl AsRef<OsStr>) {
            drop(replace(&self.name, Some(value.as_ref().to_owned())));
        }
    }

    impl Drop for Var {
        fn drop(&mut self) {
            drop(replace(&self.name, self.previous.take()));
        }
    }
}
