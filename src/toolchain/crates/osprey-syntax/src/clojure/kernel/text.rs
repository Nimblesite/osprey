//! How values print, and when two are equal.
//! Implements [FLAVOR-CLOJURE-VALUES].

pub(super) const SOURCE: &str = r###"// Text

fn clj_kindName(value: any) -> string = match value {
    _v: CljNil => "nil"
    _v: string => "A string"
    _v: bool => "A boolean"
    _v: int => "An integer"
    _v: float => "A double"
    _v: CljKeyword => "A keyword"
    _v: CljSymbol => "A symbol"
    _v: CljChar => "A character"
    _v: List<any> => "A vector"
    _v: CljSeq => "A list"
    _v: CljTable => "A map"
    _v: CljSet => "A set"
    _v: CljFun => "A function"
    _ => "An exception"
}
// Java's `Double.toString`, which Clojure prints a double with.
fn clj_floatText(value: float) -> string = {
    let text = toString(value)
    match text {
        "inf" => "##Inf"
        "-inf" => "##-Inf"
        "nan" => "##NaN"
        "-nan" => "##NaN"
        "0.0" => text
        "-0.0" => text
        _ => match abs(value) < 0.001 || abs(value) >= 10000000.0 {
            true => clj_scientific(text)
            false => text
        }
    }
}
fn clj_scientific(text: string) -> string = match startsWith(text, "-") {
    true => "-${clj_scientific(clj_tail(text, 1))}"
    false => match clj_splitAt(text, "e") {
        [digits, power] => "${clj_withPoint(digits)}E${toString(parseInt(clj_swap(power, "+", "")) ?: 0)}"
        _ => clj_moved(text)
    }
}
fn clj_withPoint(digits: string) -> string = match contains(digits, ".") {
    true => digits
    false => "${digits}.0"
}
// A plain decimal of 10^7 or more, or below 0.001, with its point moved behind the first digit.
fn clj_moved(text: string) -> string = match clj_splitAt(text, ".") {
    [whole, part] => match whole == "0" {
        true => {
            let digits = clj_trimZeros(part)
            "${clj_pointed(digits)}E-${toString(wrapAdd(wrapSub(byteLength(part), byteLength(digits)), 1))}"
        }
        false => "${clj_pointed(clj_dropZeros("${whole}${part}"))}E${toString(wrapSub(byteLength(whole), 1))}"
    }
    _ => text
}
fn clj_pointed(digits: string) -> string = {
    let more = clj_tail(digits, 1)
    match more == "" {
        true => "${clj_head(digits, 1)}.0"
        false => "${clj_head(digits, 1)}.${more}"
    }
}
fn clj_trimZeros(text: string) -> string = match startsWith(text, "0") {
    true => clj_trimZeros(clj_tail(text, 1))
    false => text
}
fn clj_dropZeros(text: string) -> string = match endsWith(text, "0") && byteLength(text) > 1 {
    true => clj_dropZeros(clj_head(text, wrapSub(byteLength(text), 1)))
    false => text
}
fn clj_swap(text: string, from: string, to: string) -> string = replace(text, from, to) ?: text
fn clj_splitAt(text: string, by: string) -> List<string> = split(text, by) ?: [text]
fn clj_tail(text: string, from: int) -> string = substring(text, from, byteLength(text)) ?: ""
fn clj_head(text: string, to: int) -> string = substring(text, 0, to) ?: ""

// `str` of one value: a string is itself, and a string inside a collection is quoted.
fn clj_strOf(value: any) -> string = match value {
    text: string => text
    _v: CljNil => ""
    c: CljChar => c.text
    number: float => match clj_floatText(number) {
        "##Inf" => "Infinity"
        "##-Inf" => "-Infinity"
        "##NaN" => "NaN"
        text => text
    }
    _ => clj_written(value)
}
// What `println` prints: no quotes at any depth.
fn clj_shown(value: any) -> string = clj_render(value, false)
// What `prn` prints: Clojure source for the value.
fn clj_written(value: any) -> string = clj_render(value, true)
fn clj_render(value: any, quoted: bool) -> string = match value {
    text: string => match quoted {
        true => clj_quotedText(text)
        false => text
    }
    number: int => toString(number)
    number: float => clj_floatText(number)
    flag: bool => match flag {
        true => "true"
        false => "false"
    }
    _v: CljNil => "nil"
    k: CljKeyword => ":${k.name}"
    s: CljSymbol => s.label
    c: CljChar => match quoted {
        true => clj_charText(c.text)
        false => c.text
    }
    items: List<any> => "[${clj_renderAll(items, quoted)}]"
    s: CljSeq => "(${clj_renderAll(s.items, quoted)})"
    t: CljTable => "{${join(mapList(mapValues(t.entries), |pair| => "${clj_render(pair.key, quoted)} ${clj_render(pair.val, quoted)}"), ", ")}}"
    s: CljSet => "#{${clj_renderAll(mapValues(s.members), quoted)}}"
    _v: CljFun => "#object[function]"
    t: CljThrown => "#error {:message ${clj_render(t.message, true)}, :data ${clj_render(t.data, true)}}"
    _ => "#object"
}
fn clj_renderAll(items: List<any>, quoted: bool) -> string = join(mapList(items, |item| => clj_render(item, quoted)), " ")
fn clj_quotedText(text: string) -> string = {
    let slashes = clj_swap(text, "\\", "\\\\")
    let quotes = clj_swap(slashes, "\"", "\\\"")
    let lines = clj_swap(quotes, "\n", "\\n")
    let tabs = clj_swap(lines, "\t", "\\t")
    "\"${clj_swap(tabs, "\r", "\\r")}\""
}
fn clj_charText(text: string) -> string = match text {
    "\n" => "\\newline"
    " " => "\\space"
    "\t" => "\\tab"
    "\r" => "\\return"
    _ => "\\${text}"
}
fn clj_printLine(args: any) -> any = {
    print(clj_renderAll(clj_itemsOf(args), false))
    clj_nil()
}
fn clj_printWritten(args: any) -> any = {
    print(clj_renderAll(clj_itemsOf(args), true))
    clj_nil()
}
fn clj_str(args: any) -> any = join(mapList(clj_itemsOf(args), |value| => clj_strOf(value)), "")
fn clj_prStr(args: any) -> any = clj_renderAll(clj_itemsOf(args), true)

// Equality. Two values are equal when they have the same key text.

fn clj_keyText(value: any) -> string = match value {
    text: string => clj_quotedText(text)
    s: CljSymbol => "'${s.label}"
    c: CljChar => clj_charText(c.text)
    items: List<any> => "(${clj_keyTexts(items)})"
    s: CljSeq => "(${clj_keyTexts(s.items)})"
    t: CljTable => "{${join(listSort(mapList(mapValues(t.entries), |pair| => "${clj_keyText(pair.key)} ${clj_keyText(pair.val)}")), ",")}}"
    s: CljSet => "#{${join(listSort(mapKeys(s.members)), ",")}}"
    number: float => match number == 0.0 {
        true => "0.0"
        false => clj_floatText(number)
    }
    _v: CljFun => clj_shown(clj_fail("UnsupportedOperationException", "Functions cannot be compared or used as keys here"))
    t: CljThrown => "#error ${t.class} ${clj_keyText(t.message)} ${clj_keyText(t.data)}"
    _ => clj_written(value)
}
fn clj_keyTexts(items: List<any>) -> string = join(mapList(items, |item| => clj_keyText(item)), " ")
fn clj_equal(a: any, b: any) -> bool = match a {
    x: int => match b {
        y: int => x == y
        _ => false
    }
    x: float => match b {
        y: float => x == y
        _ => false
    }
    x: string => match b {
        y: string => x == y
        _ => false
    }
    x: CljKeyword => match b {
        y: CljKeyword => x.name == y.name
        _ => false
    }
    _v: CljFun => match b {
        _v: CljFun => clj_keyText(a) == clj_keyText(b)
        _ => false
    }
    _ => match b {
        _v: CljFun => false
        _ => clj_keyText(a) == clj_keyText(b)
    }
}
"###;
