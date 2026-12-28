use super::TypeEnv;

#[derive(Clone, Copy, Debug)]
pub(super) enum Builtin {
    Pure,
    Runtime,
}

impl TypeEnv {
    pub(super) fn shadow_declaration(&mut self, name: &str) {
        if self.type_params(name).is_some() {
            drop(self.frame().type_params.insert(name.to_owned(), None));
        }
        if self.is_builtin(name) {
            let _ = self.frame().builtins.insert(name.to_owned(), None);
        }
        if self.carrier(name).is_some() {
            drop(self.frame().carriers.insert(name.to_owned(), None));
        }
        if self.c_callee(name).is_some() {
            drop(self.frame().c_callees.insert(name.to_owned(), None));
        }
        if self.is_declaration(name) {
            let _ = self.frame().declared.insert(name.to_owned(), false);
        }
    }

    /// Bind `name` to its function or extern declaration.
    pub(crate) fn insert_declaration(&mut self, name: &str, scheme: super::Scheme) {
        self.insert(name, scheme);
        let _ = self.frame().declared.insert(name.to_owned(), true);
    }

    /// Whether `name` is a declaration here, not a value of that name.
    pub(crate) fn is_declaration(&self, name: &str) -> bool {
        self.lookup(|frame| frame.declared.get(name))
            .is_some_and(|declared| *declared)
    }

    pub(crate) fn mark_builtin(&mut self, name: &str) {
        let _ = self
            .frame()
            .builtins
            .entry(name.to_owned())
            .or_insert(Some(Builtin::Pure));
    }

    pub(crate) fn mark_runtime_builtin(&mut self, name: &str) {
        let _ = self
            .frame()
            .builtins
            .insert(name.to_owned(), Some(Builtin::Runtime));
    }

    pub(crate) fn is_builtin(&self, name: &str) -> bool {
        self.lookup(|frame| frame.builtins.get(name))
            .is_some_and(Option::is_some)
    }

    pub(crate) fn is_runtime_builtin(&self, name: &str) -> bool {
        self.lookup(|frame| frame.builtins.get(name))
            .is_some_and(|binding| matches!(binding, Some(Builtin::Runtime)))
    }

    /// Record that `name` carries the capability originally bound as `capability`.
    pub(crate) fn set_carrier(&mut self, name: &str, capability: String) {
        drop(
            self.frame()
                .carriers
                .insert(name.to_owned(), Some(capability)),
        );
    }

    /// The source capability name `name` carries in this lexical scope, if any.
    pub(crate) fn carrier(&self, name: &str) -> Option<&str> {
        self.lookup(|frame| frame.carriers.get(name))
            .and_then(Option::as_deref)
    }

    /// Record that `name` aliases a C-callback callee (`extern` or builtin slot).
    pub(crate) fn set_c_callee(&mut self, name: &str, target: String) {
        drop(self.frame().c_callees.insert(name.to_owned(), Some(target)));
    }

    /// The C-callback callee `name` aliases in this lexical scope, if any.
    pub(crate) fn c_callee(&self, name: &str) -> Option<&str> {
        self.lookup(|frame| frame.c_callees.get(name))
            .and_then(Option::as_deref)
    }
}
