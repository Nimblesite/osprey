//! Calling values, telling kinds apart, strings and sorting.
//! Implements [FLAVOR-CLOJURE-VALUES].

pub(super) const SOURCE: &str = r#"// Calling a value

fn clj_call(f: any, args: List<any>) -> any = match f {
    fun: CljFun => {
        let work = fun.call
        work(args)
    }
    k: CljKeyword => clj_lookup(k.name, f, args, true)
    s: CljSymbol => clj_lookup(s.label, f, args, true)
    _v: CljTable => clj_lookup("a map", f, args, false)
    _v: CljSet => match length(args) {
        1 => clj_getOr(f, clj_at(args, 0), clj_nil())
        _ => clj_arity("a set", args)
    }
    _v: List<any> => match length(args) {
        1 => clj_nth(f, clj_at(args, 0))
        _ => clj_arity("a vector", args)
    }
    _ => clj_fail("ClassCastException", "${clj_kindName(f)} is not a function: ${clj_written(f)}")
}
// A keyword looks itself up in its argument, and a map looks its argument up in itself.
fn clj_lookup(name: string, f: any, args: List<any>, inArgument: bool) -> any = {
    let other = clj_at(args, 1)
    match length(args) == 1 || length(args) == 2 {
        true => match inArgument {
            true => clj_getOr(clj_at(args, 0), f, other)
            false => clj_getOr(f, clj_at(args, 0), other)
        }
        false => clj_arity(name, args)
    }
}
fn clj_apply(f: any, args: any) -> any = clj_call(f, clj_itemsOf(args))
fn clj_reduced(value: any) -> any = CljReduced { done: value }
fn clj_isReduced(value: any) -> bool = match value {
    _v: CljReduced => true
    _ => false
}
fn clj_unreduced(value: any) -> any = match value {
    r: CljReduced => r.done
    _ => clj_notA("a reference", value)
}
fn clj_reduceFrom(f: any, start: any, value: any) -> any = clj_folded(f, start, clj_itemsOf(value), 0)
fn clj_folded(f: any, acc: any, items: List<any>, i: int) -> any = match acc {
    r: CljReduced => r.done
    _ => match i >= length(items) {
        true => acc
        false => clj_folded(f, clj_call(f, [acc, clj_at(items, i)]), items, wrapAdd(i, 1))
    }
}
fn clj_reduceOwn(f: any, value: any) -> any = {
    let items = clj_itemsOf(value)
    match length(items) {
        0 => clj_call(f, [])
        _ => clj_folded(f, clj_at(items, 0), items, 1)
    }
}
fn clj_mapped(f: any, value: any) -> List<any> =
    foldList(clj_itemsOf(value), [], |out: List<any>, item| => listAppend(out, clj_call(f, [item])))
fn clj_mapSeq(f: any, value: any) -> any = clj_sequence(clj_mapped(f, value))
fn clj_filtered(f: any, value: any, keep: any) -> any =
    clj_sequence(foldList(clj_itemsOf(value), [], |out: List<any>, item| => match clj_truthy(clj_call(f, [item])) == clj_truthy(keep) {
        true => listAppend(out, item)
        false => out
    }))
fn clj_kept(f: any, value: any) -> any =
    clj_sequence(foldList(clj_itemsOf(value), [], |out: List<any>, item| => {
        let got = clj_call(f, [item])
        match got {
            _v: CljNil => out
            _ => listAppend(out, got)
        }
    }))
fn clj_run(f: any, value: any) -> any = {
    let _ = foldList(clj_itemsOf(value), clj_nil(), |_acc, item| => clj_call(f, [item]))
    clj_nil()
}
fn clj_rangeOf(from: any, to: any, by: any) -> any = match clj_same(by, 0) {
    true => clj_fail("IllegalArgumentException", "A range with a step of 0 never ends, and Osprey's Clojure flavor has no endless sequences")
    false => clj_sequence(clj_ranged(from, to, by, clj_less(0, by), []))
}
fn clj_ranged(from: any, to: any, by: any, up: bool, out: List<any>) -> List<any> = match match up {
    true => clj_less(from, to)
    false => clj_less(to, from)
} {
    true => clj_ranged(clj_add(from, by), to, by, up, listAppend(out, from))
    false => out
}

// Kinds

fn clj_isNil(value: any) -> bool = match value {
    _v: CljNil => true
    _ => false
}
fn clj_isString(value: any) -> bool = match value {
    _v: string => true
    _ => false
}
fn clj_isInt(value: any) -> bool = match value {
    _v: int => true
    _ => false
}
fn clj_isDouble(value: any) -> bool = match value {
    _v: float => true
    _ => false
}
fn clj_isBoolean(value: any) -> bool = match value {
    _v: bool => true
    _ => false
}
fn clj_isKeyword(value: any) -> bool = match value {
    _v: CljKeyword => true
    _ => false
}
fn clj_isSymbol(value: any) -> bool = match value {
    _v: CljSymbol => true
    _ => false
}
fn clj_isChar(value: any) -> bool = match value {
    _v: CljChar => true
    _ => false
}
fn clj_isVector(value: any) -> bool = match value {
    _v: List<any> => true
    _ => false
}
fn clj_isList(value: any) -> bool = match value {
    s: CljSeq => s.listed
    _ => false
}
fn clj_isSeq(value: any) -> bool = match value {
    _v: CljSeq => true
    _ => false
}
fn clj_isMap(value: any) -> bool = match value {
    _v: CljTable => true
    _ => false
}
fn clj_isSet(value: any) -> bool = match value {
    _v: CljSet => true
    _ => false
}
fn clj_isFn(value: any) -> bool = match value {
    _v: CljFun => true
    _ => false
}
fn clj_nameOf(value: any) -> any = match value {
    k: CljKeyword => clj_lastName(k.name)
    s: CljSymbol => clj_lastName(s.label)
    _v: string => value
    _ => clj_notA("a named value", value)
}
fn clj_lastName(name: string) -> string = match clj_splitAt(name, "/") {
    [_space, own] => own
    _ => name
}
fn clj_keywordOf(value: any) -> any = match value {
    text: string => clj_keyword(text)
    s: CljSymbol => clj_keyword(s.label)
    _v: CljKeyword => value
    _ => clj_nil()
}
fn clj_symbolOf(value: any) -> any = match value {
    text: string => clj_symbol(text)
    k: CljKeyword => clj_symbol(k.name)
    _v: CljSymbol => value
    _ => clj_notA("a name", value)
}

// Strings

fn clj_text(value: any) -> string = match value {
    s: string => s
    c: CljChar => c.text
    _ => {
        let _ = clj_notA("a string", value)
        ""
    }
}
fn clj_upper(value: any) -> any = toUpperCase(clj_text(value))
fn clj_lower(value: any) -> any = toLowerCase(clj_text(value))
fn clj_trimmed(value: any) -> any = trim(clj_text(value))
fn clj_joined(by: any, value: any) -> any = join(mapList(clj_itemsOf(value), |item| => clj_strOf(item)), clj_strOf(by))
fn clj_includes(value: any, part: any) -> any = contains(clj_text(value), clj_text(part))
fn clj_starts(value: any, part: any) -> any = startsWith(clj_text(value), clj_text(part))
fn clj_ends(value: any, part: any) -> any = endsWith(clj_text(value), clj_text(part))
fn clj_swapped(value: any, from: any, to: any) -> any = clj_swap(clj_text(value), clj_text(from), clj_text(to))
fn clj_splitText(value: any, by: any) -> any =
    clj_vector(mapList(clj_dropBlank(clj_splitAt(clj_text(value), clj_text(by)), clj_text(value)), |part| => clj_held(part)))
// Java drops the empty parts at the end, unless the text had no separator at all.
fn clj_dropBlank(parts: List<string>, whole: string) -> List<string> = match length(parts) > 1 && clj_lastPart(parts) == "" {
    true => clj_dropBlank(listTake(parts, wrapSub(length(parts), 1)), whole)
    false => parts
}
fn clj_lastPart(parts: List<string>) -> string = parts[wrapSub(length(parts), 1)] ?: "."
fn clj_subText(value: any, from: any, to: any) -> any = {
    let text = clj_text(value)
    let units = clj_unitCount(text, 0, 0)
    let start = clj_whole64(from)
    let end = clj_whole64(to)
    match start < 0 || end < start || end > units {
        true => clj_fail("StringIndexOutOfBoundsException", "begin ${toString(start)}, end ${toString(end)}, length ${toString(units)}")
        false => clj_cut(text, clj_unitByte(text, 0, start), clj_unitByte(text, 0, end))
    }
}
fn clj_sorted(f: any, value: any) -> any = clj_sequence(clj_mergeSort(f, clj_itemsOf(value)))
fn clj_mergeSort(f: any, items: List<any>) -> List<any> = match length(items) < 2 {
    true => items
    false => {
        let half = shiftRight(length(items), 1)
        clj_merge(f, clj_mergeSort(f, listTake(items, half)), clj_mergeSort(f, listDrop(items, half)), 0, 0, [])
    }
}
fn clj_merge(f: any, xs: List<any>, ys: List<any>, i: int, j: int, out: List<any>) -> List<any> = match i >= length(xs) {
    true => listConcat(out, listDrop(ys, j))
    false => match j >= length(ys) {
        true => listConcat(out, listDrop(xs, i))
        false => match clj_before(f, clj_at(ys, j), clj_at(xs, i)) {
            true => clj_merge(f, xs, ys, i, wrapAdd(j, 1), listAppend(out, clj_at(ys, j)))
            false => clj_merge(f, xs, ys, wrapAdd(i, 1), j, listAppend(out, clj_at(xs, i)))
        }
    }
}
// A comparator answers a number, or whether its first argument comes first.
fn clj_before(f: any, a: any, b: any) -> bool = match clj_call(f, [a, b]) {
    flag: bool => flag
    n: int => n < 0
    n: float => n < 0.0
    other => {
        let _ = clj_notNumber(other)
        false
    }
}

// What the lowering itself calls

fn clj_argCount(args: List<any>) -> int = length(args)
fn clj_hasAtLeast(args: List<any>, n: int) -> bool = length(args) >= n
fn clj_restFrom(args: List<any>, n: int) -> any = clj_seqOrNil(listDrop(args, n))
fn clj_restAfter(value: any, n: int) -> any = clj_seqOrNil(listDrop(clj_itemsOf(value), n))
fn clj_cut(text: string, from: int, to: int) -> any = match from < 0 || to < 0 {
    true => clj_halved()
    false => substring(text, from, to) ?: ""
}
// `& {:keys [a]}` takes its keys and values one after the other.
fn clj_asTable(value: any) -> any = match value {
    s: CljSeq => match s.items {
        [only] => only
        _ => clj_table(s.items)
    }
    _ => value
}
fn clj_hasEntry(value: any, key: any) -> bool = match value {
    items: List<any> => match key {
        i: int => i >= 0 && i < length(items)
        _ => false
    }
    t: CljTable => mapContains(t.entries, clj_keyText(key))
    s: CljSet => mapContains(s.members, clj_keyText(key))
    _ => false
}
fn clj_tableOf(items: any) -> any = clj_table(clj_itemsOf(items))
fn clj_listFrom(items: any) -> any = clj_listOf(clj_itemsOf(items))
fn clj_setFrom(items: any) -> any = clj_setOf(clj_itemsOf(items))
fn clj_special(name: string) -> any = match name {
    "inf" => floatDiv(1.0, 0.0)
    "-inf" => floatDiv(-1.0, 0.0)
    _ => floatDiv(0.0, 0.0)
}
fn clj_isFault(result: any) -> bool = match result {
    _v: CljFault => true
    _ => false
}
fn clj_faultOf(result: any) -> any = match result {
    f: CljFault => f.why
    _ => clj_nil()
}
fn clj_unlessFault(result: any) -> any = match result {
    f: CljFault => perform CljRaise.raise(f.why)
    _ => result
}
fn clj_noMatch(value: any) -> any = clj_fail("IllegalArgumentException", "No matching clause: ${clj_strOf(value)}")
fn clj_failWith(class: any, message: any) -> any = clj_fail(clj_text(class), clj_strOf(message))
"#;
