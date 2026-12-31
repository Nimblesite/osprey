//! Type checking: initialize.
use super::{names, Checker, CtorInfo, InferCtx, Variance};
use osprey_ast::contextual_records::{HTTP_RESPONSE, HTTP_RESPONSE_FIELDS};

impl Checker {
    pub(super) fn new() -> Checker {
        let mut c = Checker {
            ctx: InferCtx::new(),
            effects: crate::builtins::builtin_effects(),
            expression_types: Some(osprey_ast::fast_hash::FastMap::default()),
            fn_params: crate::staging::signal_parameter_names(),
            defer_arith: true,
            ..Checker::default()
        };
        c.register_result_ctors();
        c.register_builtin_variances();
        // Burn the ids the builtin schemes hand-write as quantified binders, so
        // no live inference variable collides with them: `RESERVED_SCHEME_VARS`.
        for _ in 0..crate::builtins::RESERVED_SCHEME_VARS {
            drop(c.ctx.fresh());
        }
        c
    }

    /// Built-in constructors' declared variance: producers are covariant in
    /// what they produce; `Map` keys are looked up (invariant) while values
    /// only flow out. Implements [TYPE-VARIANCE-ASSIGN].
    pub(super) fn register_builtin_variances(&mut self) {
        self.ctx.set_variance(
            names::RESULT,
            vec![Variance::Covariant, Variance::Covariant],
        );
        self.ctx
            .set_variance(names::LIST, vec![Variance::Covariant]);
        self.ctx
            .set_variance(names::FIBER, vec![Variance::Covariant]);
        self.ctx
            .set_variance(names::MAP, vec![Variance::Invariant, Variance::Covariant]);
    }

    /// One `Result<T, E>` constructor: a variant of `Result` over both its
    /// parameters, carrying the single field `field`.
    fn insert_result_ctor(&mut self, name: &str, field: (&str, &str)) {
        drop(self.ctors.insert(
            name.into(),
            CtorInfo {
                owner: names::RESULT.into(),
                owner_is_record: false,
                type_params: vec!["T".into(), "E".into()],
                fields: vec![(field.0.into(), field.1.into())],
            },
        ));
    }

    /// Built-in `Result` constructors `Success { value: T }` / `Error { message: E }`.
    pub(super) fn register_result_ctors(&mut self) {
        self.insert_result_ctor(names::SUCCESS, ("value", "T"));
        // The payload IS the error type: `Error { message: e }` infers `E`
        // from `e`, whatever its type. Implements [ERR-PAYLOAD].
        self.insert_result_ctor(names::ERROR, ("message", "E"));
        drop(self.union_variants.insert(
            names::RESULT.into(),
            vec![names::SUCCESS.into(), names::ERROR.into()],
        ));
        // Built-in HttpResponse record returned by HTTP request handlers.
        drop(
            self.ctors.insert(
                HTTP_RESPONSE.into(),
                CtorInfo {
                    owner: HTTP_RESPONSE.into(),
                    owner_is_record: true,
                    type_params: Vec::new(),
                    fields: HTTP_RESPONSE_FIELDS
                        .map(|(name, ty)| (name.into(), ty.into()))
                        .into(),
                },
            ),
        );
    }
}
