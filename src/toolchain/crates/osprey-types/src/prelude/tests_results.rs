use super::*;

#[test]
fn option_prelude_attaches_from_constructor_pattern_or_type_annotation_and_respects_shadows() {
    assert_offers_attach_once(
        &[
            "let x = Some { value: 7 }\nprint(\"${x}\")\n",
            "let x: Option<int> = None\nprint(\"${x}\")\n",
            "fn id(o: Option<int>) -> Option<int> = o\nprint(\"ok\")\n",
            "fn show(o) = match o { Some { value } => value  None => 0 }\nprint(\"ok\")\n",
            "let line = input()\nprint(\"ok\")\n",
        ],
        "Option",
    );
    assert_type_checks(
        "fn getOrZero(o: Option<int>) -> int = match o {\n\
             Some { value } => value\n\
             None => 0\n\
         }\n\
         let a = Some { value: 42 }\n\
         let b: Option<int> = None\n\
         let line = match input() { Some { value } => value  None => \"\" }\n\
         print(\"${getOrZero(a)}/${getOrZero(b)}/${line}\")\n",
        "Option<T> construction, annotation, input(), and matching",
    );
    assert_left_as_written(&[
        "type Option<T> = Present { item: T } | Absent\nlet x = Absent\n",
        "type Maybe = Some { n: int } | Empty\nlet x = Some { n: 1 }\n",
    ]);
    let own_success = "type Status = Success | Failed\n\
        let o: Option<Status> = Some { value: Success }\n\
        match o { Some { value } => match value { Success => print(\"ok\") Failed => print(\"no\") } None => print(\"none\") }\n";
    let names = attached_names(own_success);
    assert!(names.contains(&"Option".to_string()), "{names:?}");
    assert_none_attached(
        &names,
        &["andThen", "orDefault", "mapError", "discardError"],
    );
    assert_type_checks(own_success, "Option works beside user-defined Success");
}

#[test]
fn result_helpers_or_default_map_error_and_discard_error_attach_and_type_check() {
    assert_offers_attach_once(
        &[
            "print(\"${orDefault(parseInt(\"7\"), 0)}\")\n",
            "let r = mapError(parseInt(\"bad\"), fn(e) => \"err:${e}\")\nprint(\"${r}\")\n",
        ],
        "andThen orDefault mapError",
    );
    assert_offers_attach_once(
        &["let o = discardError(parseInt(\"7\"))\nprint(\"${o}\")\n"],
        "Option discardError",
    );
    assert_type_checks(
        "let ok = orDefault(parseInt(\"9\"), 0)\n\
         let fb = orDefault(parseInt(\"bad\"), 5)\n\
         let mapped = mapError(parseInt(\"bad\"), fn(e) => \"wrapped:${e}\")\n\
         let kept = mapError(parseInt(\"3\"), fn(e) => \"wrapped:${e}\")\n\
         let optOk = discardError(parseInt(\"11\"))\n\
         let optNone = discardError(parseInt(\"bad\"))\n\
         let val = match optOk { Some { value } => value  None => 0 }\n\
         let miss = match optNone { Some { value } => value  None => 1 }\n\
         print(\"${ok}/${fb}/${val}/${miss}/${mapped}/${kept}\")\n",
        "orDefault, mapError, and discardError type-check together",
    );
}

#[test]
fn checked_arith_attaches_arith_fault_and_types_failure_as_arith_fault() {
    assert_offers_attach_once(
        &[
            "let r = checkedAdd(1, 2)\n",
            "let r = checkedSub(1, 2)\n",
            "let r = checkedMul(1, 2)\n",
            "let f = ArithFault { kind: Overflow }\n",
            "fn f(a) = try a + 1\n",
            "fn ok() = gpuSatisfies(toGpu([1, 2]), fn(b) => gpuEquals(gpuFold(b, 0, wrapAdd), 3))\n",
        ],
        "ArithKind ArithFault",
    );
    assert_type_checks(
        "fn classify(a, b) -> string = match checkedAdd(a, b) {\n\
             Success { value } => toString(value)\n\
             Error { message: error } => match error.kind {\n\
                 Overflow => \"ovf\"\n\
                 DivideByZero => \"div0\"\n\
                 RemainderByZero => \"rem0\"\n\
             }\n\
         }\n\
         let s: Result<int, ArithFault> = checkedSub(10, 3)\n\
         let m: Result<int, ArithFault> = checkedMul(2, 4)\n\
         print(\"${classify(1, 2)}/${s ?: 0}/${m ?: 0}\")\n",
        "checkedAdd/Sub/Mul return Result<int, ArithFault>",
    );
    for bad in [
        "type ArithFault = { kind: int }\nlet x = 1\n",
        "type ArithKind = Bad\nlet x = 1\n",
    ] {
        let errs = crate::check_program(&program(bad));
        assert!(!errs.is_empty(), "must reject redeclaring built-in: {bad}");
    }
    assert_left_as_written(&["type MathError = DivZero | Overflow { by: int }\nlet x = DivZero\n"]);
}
