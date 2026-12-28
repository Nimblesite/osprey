//! Type checking: signatures.
use super::{
    type_expr_to_type, Checker, ExternParameter, HashMap, ParamName, Parameter, Scheme, Type,
    TypeEnv, TypeError, TypeExpr, TypeParam,
};

/// An extern's resolved parameter and return types. Its annotation language
/// declares no type parameters, so every annotation converts against one empty
/// binder environment — the same conversion `collect_extern` always performed.
fn extern_signature(
    parameters: &[ExternParameter],
    return_type: Option<&TypeExpr>,
) -> (Vec<Type>, Type) {
    let empty = HashMap::new();
    let params = parameters
        .iter()
        .map(|p| type_expr_to_type(&p.ty, &empty))
        .collect();
    let ret = return_type.map_or_else(Type::unit, |r| type_expr_to_type(r, &empty));
    (params, ret)
}

impl Checker {
    pub(super) fn collect_extern(
        &mut self,
        name: &str,
        parameters: &[ExternParameter],
        return_type: Option<&TypeExpr>,
        env: &mut TypeEnv,
    ) {
        if self.rejects_redeclaration(name) {
            return;
        }
        let (params, ret) = extern_signature(parameters, return_type);
        let _ = self.extern_fns.insert(name.to_owned());
        // Publishing the resolved signature is what lets the backend type FFI
        // calls with the declared parameter/return types (a `Ptr` as `i8*`, not
        // the `i64` default) — same as `collect_function`.
        self.publish_signature(name, parameters, params, ret, env);
    }

    /// One name is one declaration. A second signature — a function after an
    /// extern, an extern after a function, or a repeated extern — would
    /// silently republish a different ABI under the same symbol, so both
    /// collectors reject it in either order through this one check.
    pub(super) fn rejects_redeclaration(&mut self, name: &str) -> bool {
        if self.fn_sigs.contains_key(name) {
            self.errors
                .push(TypeError::new(format!("duplicate definition `{name}`")));
            return true;
        }
        false
    }

    /// Record a declaration's parameter names, publish its resolved signature
    /// for the backend, and bind it monomorphically in `env`. Both collectors
    /// (extern and function) finish here, so a signature can never reach one
    /// table and miss another.
    pub(super) fn publish_signature<P: ParamName>(
        &mut self,
        name: &str,
        parameters: &[P],
        params: Vec<Type>,
        ret: Type,
        env: &mut TypeEnv,
    ) {
        self.record_fn_params(name, parameters);
        drop(
            self.fn_sigs
                .insert(name.to_string(), (params.clone(), ret.clone())),
        );
        env.insert_declaration(name, Scheme::mono(Type::fun(params, ret)));
    }

    /// The parameter types pass one gave `name`, shared with its body.
    pub(crate) fn signature_parameters(&self, name: &str) -> Vec<Type> {
        self.fn_sigs
            .get(name)
            .map_or_default(|(params, _)| params.clone())
    }

    /// Record a function/extern's positional parameter names (for named-argument
    /// reordering at call sites). Generic over the two parameter node types,
    /// which both carry a `name`.
    pub(super) fn record_fn_params<P: ParamName>(&mut self, name: &str, parameters: &[P]) {
        drop(
            self.fn_params.insert(
                name.to_string(),
                parameters
                    .iter()
                    .map(|p| p.param_name().to_string())
                    .collect(),
            ),
        );
    }

    pub(super) fn collect_function(
        &mut self,
        name: &str,
        type_params: &[TypeParam],
        (parameters, return_type): (&[Parameter], Option<&TypeExpr>),
        position: Option<osprey_ast::Position>,
        env: &mut TypeEnv,
    ) {
        // The testing built-ins are shadowable by design [TESTING-SHADOWING]:
        // a user `fn test/expect/check` replaces the built-in scheme below.
        if self.builtins.contains(name) && !crate::builtins::SHADOWABLE_BUILTINS.contains(&name) {
            self.errors.push(TypeError::new(format!(
                "cannot redefine built-in function `{name}`"
            )));
            return;
        }
        if self.rejects_redeclaration(name) {
            return;
        }
        // Declared type parameters (`fn map<T, U>`) bind to fresh inference
        // variables so every `T` in the signature is the SAME variable —
        // without a binder, `T` would be a nominal type named "T".
        // Implements [TYPE-GENERICS-FN].
        let mut typarams = HashMap::new();
        for tp in type_params {
            let v = self.ctx.fresh();
            if typarams.insert(tp.name.clone(), v).is_some() {
                self.errors.push(TypeError::new(format!(
                    "duplicate type parameter `{}`",
                    tp.name
                )));
            }
        }
        let params: Vec<Type> = parameters
            .iter()
            .map(|p| match &p.ty {
                Some(te) => self.annotation_type(te, &typarams, te.position.or(position)),
                None => self.ctx.fresh(),
            })
            .collect();
        let ret = match return_type {
            Some(te) => self.annotation_type(te, &typarams, te.position.or(position)),
            None => self.ctx.fresh(),
        };
        let ordered: Vec<Type> = type_params
            .iter()
            .filter_map(|p| typarams.get(&p.name).cloned())
            .collect();
        drop(self.fn_typarams.insert(name.to_string(), typarams));
        let fun_ty = Type::fun(params.clone(), ret.clone());
        self.publish_signature(name, parameters, params, ret, env);
        // A declared binder closes the signature, so the scheme is quantified
        // HERE — at collection — not only after the body is inferred. Bodies
        // are inferred in file order, so a caller in an earlier file would
        // otherwise share one instantiation with every later call site
        // (#277), and a mutually recursive group would chain its binders
        // through the still-monomorphic sibling (#278). Body inference keeps
        // the very same variables via `fn_sigs`, and the end-of-body
        // generalization republishes the constrained scheme as before.
        // Implements [TYPE-GENERICS-FN].
        if !ordered.is_empty() {
            let vars = ordered
                .iter()
                .filter_map(|ty| match ty {
                    Type::Var(v) => Some(*v),
                    _ => None,
                })
                .collect();
            env.insert_declaration(name, Scheme::poly(vars, fun_ty));
        }
        env.declare_type_params(name, ordered);
    }
}
