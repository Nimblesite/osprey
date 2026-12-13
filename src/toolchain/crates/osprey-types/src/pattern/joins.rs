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

    /// Join container elements: any erased element keeps the whole element type
    /// erased regardless of order, while `never` elements stay bottom without
    /// deciding the element type ([TYPE-ANY], [TYPE-NEVER-BOTTOM]).
    pub(crate) fn join_elements(&mut self, elem: Type, items: Vec<Type>) -> Type {
        if items
            .iter()
            .any(|ty| self.ctx.apply(ty).is_named(names::ANY))
        {
            let concrete: Vec<Type> = items
                .into_iter()
                .filter(|ty| !self.ctx.expose(ty).is_named(names::NEVER))
                .collect();
            return self.erased_match_result(&concrete);
        }
        for item in &items {
            if self.ctx.prune(item).is_named(names::NEVER) {
                self.push_assign(&elem, item);
            } else {
                self.push_unify(&elem, item);
            }
        }
        elem
    }

    pub(crate) fn erased_match_result(&mut self, bodies: &[Type]) -> Type {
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

    #[test]
    fn list_and_map_literals_never_recover_any_through_literals_or_concrete_elements() {
        for source in [
            "fn toAny(s: string) -> any = s\nfn bad() -> List<int> = [42, toAny(\"boom\")]\n",
            "fn toAny(s: string) -> any = s\nfn bad() -> List<float> = [1.5, toAny(\"boom\")]\n",
            "fn toAny(s: string) -> any = s\nfn bad(x: int) -> List<int> = [x, toAny(\"boom\")]\n",
            "fn toAny(s: string) -> any = s\nfn bad() -> Map<string, int> = {\"a\": 42, \"b\": toAny(\"boom\")}\n",
            "fn toAny(s: string) -> any = s\nfn bad(x: int) -> Map<string, int> = {\"a\": x, \"b\": toAny(\"boom\")}\n",
        ] {
            bad_with(source, "cannot be used as");
        }
        for source in [
            "fn toAny(s: string) -> any = s\nfn good() -> List<any> = [42, toAny(\"boom\")]\n",
            "fn toAny(s: string) -> any = s\nfn good() -> Map<string, any> = {\"a\": 42, \"b\": toAny(\"boom\")}\n",
        ] {
            ok(source);
        }
    }

    #[test]
    fn control_abort_handler_keeps_erased_answer_and_rejects_concrete_recovery() {
        for (source, snippet) in [
            (
                "effect Boom { control abort fail: fn(int) -> never }\n\
                 fn toAny(s: string) -> any = s\n\
                 fn bad(flag: bool) -> int = {\n\
                     handle Boom { fail _ => toAny(\"boom\") }\n\
                     match flag { true => perform Boom.fail(1) false => 42 }\n\
                 }\n",
                "it is `any` and that result is `int`",
            ),
            (
                "effect Boom { control abort fail: fn(int) -> never }\n\
                 fn toAny(s: string) -> any = s\n\
                 fn bad(flag: bool) -> float = {\n\
                     handle Boom { fail _ => toAny(\"boom\") }\n\
                     match flag { true => perform Boom.fail(1) false => 1.5 }\n\
                 }\n",
                "it is `any` and that result is `float`",
            ),
            (
                "effect Boom { control abort fail: fn(int) -> never }\n\
                 fn toAny(s: string) -> any = s\n\
                 fn bad(flag: bool) -> any = {\n\
                     handle Boom { fail _ => toAny(\"boom\") }\n\
                     match flag { true => perform Boom.fail(1) false => 42 }\n\
                 }\n",
                "it is `any` and that result is `int`",
            ),
            (
                "effect Boom { control abort a: fn() -> never\n\
                               control abort b: fn() -> never }\n\
                 fn toAny(s: string) -> any = s\n\
                 fn bad(flag: bool) -> int = {\n\
                     handle Boom { a => 42\n b => toAny(\"boom\") }\n\
                     match flag { true => perform Boom.a() false => perform Boom.b() }\n\
                 }\n",
                "cannot be used as `int`",
            ),
        ] {
            bad_with(source, snippet);
        }
        let join = "effect Boom { control abort a: fn() -> never\n\
                                  control abort b: fn() -> never }\n\
            fn toAny(s: string) -> any = s\n\
            fn good(flag: bool) -> any = {\n\
                handle Boom { a => 42\n b => toAny(\"boom\") }\n\
                match flag { true => perform Boom.a() false => perform Boom.b() }\n\
            }\n";
        ok(join);
        let parsed = parse_program(join);
        let types = crate::infer_program(&parsed.program);
        assert!(
            types
                .handler_ops
                .values()
                .next()
                .and_then(|site| site.answer.as_ref())
                .is_some_and(|ty| ty.is_named(crate::names::ANY)),
            "never-body handler joining literal + any arms must stay `any`, got {:?}",
            types.handler_ops
        );
    }
}
