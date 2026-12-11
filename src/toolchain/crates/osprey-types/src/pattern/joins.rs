use crate::check::Checker;
use crate::ty::{names, Type};

impl Checker {
    /// A known erased arm keeps the whole result erased, regardless of arm
    /// order. A concrete result annotation must still pass one-way assignment.
    /// Implements [TYPE-ANY].
    pub(crate) fn match_result(&mut self, result: Type, mut bodies: Vec<Type>) -> Type {
        if !bodies.is_empty() {
            bodies.retain(|ty| !self.ctx.expose(ty).is_named(names::NEVER));
            if bodies.is_empty() {
                return Type::con(names::NEVER, Vec::new());
            }
        }
        if bodies
            .iter()
            .any(|ty| self.ctx.apply(ty).is_named(names::ANY))
        {
            return self.erased_match_result(&bodies);
        }
        for body in &bodies {
            self.push_unify(&result, body);
        }
        result
    }

    fn erased_match_result(&mut self, bodies: &[Type]) -> Type {
        let result = Type::con(names::ANY, Vec::new());
        for body in bodies {
            self.push_assign(&result, body);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::{bad_with, ok};
    use osprey_syntax::parse_program;

    #[test]
    fn never_flows_into_value_types_without_deciding_reachable_match_arms() {
        let source = "
            fn relay(missing: never) = missing
            fn accept(missing: never) -> int = missing
            fn recoverFirst(flag: bool, missing: never) = match flag {
                true => missing
                false => 42
            }
            fn recoverLast(flag: bool, missing: never) = match flag {
                false => 42
                true => missing
            }
            fn neither(flag: bool, missing: never) = match flag {
                false => missing
                true => missing
            }
        ";
        ok(source);
        let types = crate::infer_program(&parse_program(source).program);
        for (function, expected) in [
            ("relay", "never"),
            ("accept", "int"),
            ("recoverFirst", "int"),
            ("recoverLast", "int"),
            ("neither", "never"),
        ] {
            assert!(
                types
                    .return_type(function)
                    .is_some_and(|ty| ty.is_named(expected)),
                "{function}"
            );
        }
        bad_with("fn impossible() -> never = 42\n", "do not match");
        bad_with(
            "fn impossible(value: any) -> never = value\n",
            "cannot be used as `never`",
        );
    }

    #[test]
    fn a_known_erased_match_arm_keeps_the_join_erased_in_either_order() {
        for arms in [
            "true => Viewed { text: \"new\" } false => old",
            "true => old false => Viewed { text: \"new\" }",
        ] {
            let source = format!(
                "type Viewed = {{ text: string }}\nfn choose(flag, old: any) = match flag {{ {arms} }}\n"
            );
            ok(&source);
            let parsed = parse_program(&source);
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            let types = crate::infer_program(&parsed.program);
            let (_, returned) = types.functions.get("choose").expect("inferred function");
            assert!(
                returned.is_named(crate::names::ANY),
                "unsafe inferred join: {returned:?}"
            );
        }
    }

    #[test]
    fn a_match_cannot_recover_an_erased_arm_by_its_return_annotation() {
        bad_with(
            "type Viewed = { text: string }\nfn choose(flag, old: any) -> Viewed = match flag { true => Viewed { text: \"new\" } false => old }\n",
            "In the body of `choose`, an `any` value cannot be used as `Viewed`, because `any` hides its type. Match it with a structural pattern such as `{ field, .. }` instead.",
        );
    }

    #[test]
    fn an_erased_match_join_cannot_erase_an_anonymous_record_arm() {
        for arms in [
            "true => { text: \"new\" } false => old",
            "true => old false => { text: \"new\" }",
        ] {
            bad_with(
                &format!("fn choose(flag, old: any) = match flag {{ {arms} }}\n"),
                "An anonymous record cannot become `any`. Declare its fields as a named type and build the record with that type first.",
            );
        }
    }
}
