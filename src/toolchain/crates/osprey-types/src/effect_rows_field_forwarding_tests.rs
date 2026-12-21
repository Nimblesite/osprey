//! Forwarding callback parameters into row-declared record fields ([EFFECTS-FIELD-ROWS]).
use crate::check::check_program_exports;
use crate::effect_rows_tests::{assert_accepted, assert_rejected_with};

const CONTROL: &str = "effect Alarm { ring: fn() -> int }\n\
    type Control = { press: fn(string) -> int ![] }\n\
    fn make(f) = Control { press: f }\n";

#[test]
fn wrapper_forwarding_pure_callback_into_field_row_is_accepted() {
    assert_accepted(&format!(
        "{CONTROL}let control = make(fn(text) => length(text))\n\
         print(toString(control.press(\"ok\")))\n"
    ));
}

#[test]
fn wrapper_forwarding_effectful_callback_is_rejected_even_inside_handler() {
    assert_rejected_with(
        &format!(
            "{CONTROL}fn main() = {{\n\
                 handle Alarm {{ ring => 7 }}\n\
                 let control = make(fn(text) => perform Alarm.ring())\n\
                 print(toString(control.press(\"x\")))\n\
             }}\n"
        ),
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    assert_rejected_with(
        "type Control = { show: fn(string) -> Unit ![] }\n\
         fn make(f) = Control { show: f }\n\
         let control = make(fn(t) => print(t))\n",
        &["but the stored function uses print"],
    );
}

#[test]
fn handler_inside_wrapper_around_construction_cannot_discharge_stored_callback() {
    assert_rejected_with(
        "effect Alarm { ring: fn() -> int }\n\
         type Control = { press: fn(string) -> int ![] }\n\
         fn tricky(f) = { handle Alarm { ring => 7 }\nControl { press: f } }\n\
         let control = tricky(fn(text) => perform Alarm.ring())\n",
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
}

#[test]
fn handler_inside_stored_closure_discharges_forwarded_callback_for_field_row() {
    assert_accepted(
        "effect Alarm { ring: fn() -> int }\n\
         type Control = { press: fn(string) -> int ![] }\n\
         fn safeWrap(f) = Control { press: fn(text) => { handle Alarm { ring => 7 }\nf(text) } }\n\
         let control = safeWrap(fn(text) => perform Alarm.ring())\n\
         print(toString(control.press(\"ok\")))\n",
    );
}

#[test]
fn multi_level_and_good_plus_bad_callers_enforce_field_row_independently() {
    assert_accepted(&format!(
        "{CONTROL}fn wrap2(g) = make(g)\n\
         let control = wrap2(fn(text) => length(text))\n"
    ));
    assert_rejected_with(
        &format!(
            "{CONTROL}fn wrap2(g) = make(g)\n\
             let control = wrap2(fn(text) => perform Alarm.ring())\n"
        ),
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    // A passing call must never erase a failing call to the same wrapper.
    assert_rejected_with(
        &format!(
            "{CONTROL}let bad = make(fn(text) => perform Alarm.ring())\n\
             let good = make(fn(text) => length(text))\n"
        ),
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
}

#[test]
fn uncalled_lambda_and_returned_closure_still_report_forwarded_field_row_violations() {
    assert_rejected_with(
        &format!(
            "{CONTROL}fn dead() = {{\n\
                 let _ = fn() => make(fn(text) => perform Alarm.ring())\n\
                 0\n\
             }}\n"
        ),
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    assert_rejected_with(
        "effect Alarm { ring: fn() -> int }\n\
         type Control = { press: fn(string) -> int ![] }\n\
         fn maker(f) = fn() => Control { press: f }\n\
         let thunk = maker(fn(text) => perform Alarm.ring())\n",
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
}

#[test]
fn generic_record_wrapper_checks_instantiated_effect_row() {
    let base = "effect Read<T> { get: fn() -> T }\n\
        type Box<T> = { work: fn() -> T ![Read<T>] }\n\
        fn wrap<T>(work: fn() -> T) = Box { work: work }\n";
    assert_accepted(&format!(
        "{base}let ok = wrap<int>(fn() => perform Read<int>.get())\n"
    ));
    assert_rejected_with(
        &format!(
            "{base}let bad = wrap<int>(fn() => {{ let _ = perform Read<string>.get()\n1 }})\n"
        ),
        &["The field `work` of `Box` allows only the effects ![Read], but the stored function performs Read<string>.get"],
    );
}

#[test]
fn record_update_and_opaque_argument_wrappers_enforce_field_rows() {
    assert_accepted(&format!(
        "{CONTROL}fn change(control: Control, f) = control {{ press: f }}\n\
         let c = change(make(fn(t) => 1), fn(t) => length(t))\n"
    ));
    assert_rejected_with(
        &format!(
            "{CONTROL}fn change(control: Control, f) = control {{ press: f }}\n\
             let c = change(make(fn(t) => 1), fn(t) => perform Alarm.ring())\n"
        ),
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    assert_rejected_with(
        &format!(
            "{CONTROL}extern fn foreignCb() -> fn(string) -> int\n\
             let c = make(foreignCb())\n"
        ),
        &["The field `press` of `Control` allows only the effects ![]"],
    );
}

#[test]
fn nested_field_row_wrappers_check_both_outer_and_inner_obligations() {
    let base = "effect Alarm { ring: fn() -> int }\n\
        type Button = { onPressed: fn(int) -> int ![] }\n\
        type View = { initial: int, build: fn(int) -> Button ![] }\n\
        fn button(onPressed) = Button { onPressed: onPressed }\n\
        fn stateful(initial, build) = View { initial: initial, build: build }\n\
        fn makeTally(step) = stateful(0, fn(count) => button(step))\n";
    assert_accepted(&format!(
        "{base}let ok = makeTally(fn(c) => satAdd(c, 1))\n"
    ));
    assert_rejected_with(
        &format!("{base}let bad = makeTally(fn(c) => perform Alarm.ring())\n"),
        &["The field `onPressed` of `Button` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    assert_rejected_with(
        &format!(
            "{base}let badBuild = stateful(0, fn(count) => {{ let _ = perform Alarm.ring()\nbutton(fn(c) => c) }})\n"
        ),
        &["The field `build` of `View` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
}

#[test]
fn uninstantiated_field_row_wrapper_is_rejected_as_library_export() {
    let parsed = osprey_syntax::parse_program(CONTROL);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let errors = check_program_exports(&parsed.program, &["make"]);
    assert!(
        !errors.is_empty(),
        "exporting an uninstantiated wrapper must fail closed"
    );
}

#[test]
fn optional_and_variant_callback_wrappers_forward_none_some_and_reject_effects() {
    let base = "effect Alarm { ring: fn() -> int }\n\
        type Option<T> = Some { value: T } | None\n\
        type UiNode = UiText { data: string } | Button { onPressed: fn(int) -> int ![], child: UiNode }\n\
        type View = { initial: int, build: fn(int) -> UiNode ![] }\n\
        type OptBtn = { onPressed: Option<fn(int) -> int> ![] }\n\
        fn button(onPressed, child) = Button { onPressed: onPressed, child: child }\n\
        fn stateful(initial, build) = View { initial: initial, build: build }\n\
        fn makeOpt(onPressed) = OptBtn { onPressed: onPressed }\n";
    assert_accepted(&format!(
        "{base}let v = stateful(0, fn(count) => button(fn(c) => satAdd(c, 1), UiText {{ data: \"hi\" }}))\n\
         let a = makeOpt(None)\n\
         let b = makeOpt(Some {{ value: fn(c) => satAdd(c, 1) }})\n"
    ));
    assert_rejected_with(
        &format!("{base}let bad = makeOpt(Some {{ value: fn(c) => perform Alarm.ring() }})\n"),
        &["The field `onPressed` of `OptBtn` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
    assert_rejected_with(
        &format!(
            "{base}extern fn opaqueOpt() -> Option<fn(int) -> int>\n\
             let bad = makeOpt(opaqueOpt())\n"
        ),
        &["The field `onPressed` of `OptBtn` allows only the effects ![]"],
    );
    assert_accepted(&format!(
        "{base}effect ReadOpt {{ get: fn() -> Option<fn(int) -> int> }}\n\
         let ok = {{ handle ReadOpt {{ get => None }}\nOptBtn {{ onPressed: perform ReadOpt.get() }} }}\n"
    ));
    assert_rejected_with(
        &format!(
            "{base}effect ReadOpt {{ get: fn() -> Option<fn(int) -> int> }}\n\
             fn fromEffect() = OptBtn {{ onPressed: perform ReadOpt.get() }}\n\
             let bad = {{ handle ReadOpt {{ get => None }}\nfromEffect() }}\n"
        ),
        &["The field `onPressed` of `OptBtn` allows only the effects ![]"],
    );
    assert_rejected_with(
        "effect Alarm { ring: fn() -> int }\n\
         type Control = { press: fn(string) -> int ![] }\n\
         fn maskedCheck(f) = Control { press: fn(t) => mask Alarm { f(t) } }\n\
         let bad = maskedCheck(fn(t) => perform Alarm.ring())\n",
        &["The field `press` of `Control` allows only the effects ![], but the stored function performs Alarm.ring"],
    );
}
