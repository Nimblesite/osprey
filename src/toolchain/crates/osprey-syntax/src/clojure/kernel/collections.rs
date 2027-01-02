//! Vectors, lists, maps and sets.
//! Implements [FLAVOR-CLOJURE-VALUES].

pub(super) const SOURCE: &str = r#"// Collections

fn clj_at(items: List<any>, i: int) -> any = match items[i] {
    Success { value } => value
    Error { message: _ } => clj_nil()
}
fn clj_charsFrom(text: string, i: int, out: List<any>) -> List<any> = match i >= byteLength(text) {
    true => out
    false => {
        let next = wrapAdd(i, clj_charWidth(text, i))
        clj_charsFrom(text, next, listAppend(out, clj_character(substring(text, i, next) ?: "")))
    }
}
// Java counts text in units of 16 bits: a character of four bytes takes two [FLAVOR-CLOJURE-TEXT].
fn clj_unitCount(text: string, i: int, units: int) -> int = match i >= byteLength(text) {
    true => units
    false => {
        let width = clj_charWidth(text, i)
        clj_unitCount(text, wrapAdd(i, width), wrapAdd(units, clj_unitsOf(width)))
    }
}
fn clj_unitsOf(width: int) -> int = match width == 4 {
    true => 2
    false => 1
}
// The byte where a unit starts, `left` units after byte `i`: -1 in the middle of a character.
fn clj_unitByte(text: string, i: int, left: int) -> int = match left < 1 {
    true => match left == 0 {
        true => i
        false => -1
    }
    false => {
        let width = clj_charWidth(text, i)
        clj_unitByte(text, wrapAdd(i, width), wrapSub(left, clj_unitsOf(width)))
    }
}
fn clj_halved() -> any = clj_fail("UnsupportedOperationException", "Osprey's Clojure flavor cannot take half of a character")
fn clj_unitAt(text: string, unit: int, other: any) -> any = match unit < 0 || unit >= clj_unitCount(text, 0, 0) {
    true => other
    false => {
        let start = clj_unitByte(text, 0, unit)
        match start < 0 || clj_charWidth(text, start) == 4 {
            true => clj_halved()
            false => clj_character(substring(text, start, wrapAdd(start, clj_charWidth(text, start))) ?: "")
        }
    }
}
// What a program's own `count` answers. The runtime counts items.
fn clj_counted(value: any) -> any = match value {
    text: string => clj_unitCount(text, 0, 0)
    _ => clj_count(value)
}
fn clj_entry(pair: CljPair) -> any = clj_vector([pair.key, pair.val])
// The items of anything `seq` takes.
fn clj_itemsOf(value: any) -> List<any> = match value {
    items: List<any> => items
    s: CljSeq => s.items
    _v: CljNil => []
    t: CljTable => mapList(mapValues(t.entries), |pair| => clj_entry(pair))
    s: CljSet => mapValues(s.members)
    text: string => clj_charsFrom(text, 0, [])
    _ => {
        let _ = clj_fail("IllegalArgumentException", "Don't know how to create ISeq from: ${clj_written(value)}")
        []
    }
}
fn clj_count(value: any) -> any = match value {
    items: List<any> => length(items)
    s: CljSeq => length(s.items)
    t: CljTable => mapLength(t.entries)
    s: CljSet => mapLength(s.members)
    _ => length(clj_itemsOf(value))
}
fn clj_first(value: any) -> any = clj_at(clj_itemsOf(value), 0)
fn clj_rest(value: any) -> any = match value {
    s: CljSeq => CljSeq { items: listDrop(s.items, 1), listed: s.listed || length(s.items) < 2 }
    _ => clj_dropped(clj_itemsOf(value))
}
fn clj_dropped(items: List<any>) -> any = CljSeq { items: listDrop(items, 1), listed: length(items) < 2 }
fn clj_seq(value: any) -> any = match value {
    s: CljSeq => match length(s.items) {
        0 => clj_nil()
        _ => value
    }
    _ => clj_seqOrNil(clj_itemsOf(value))
}
fn clj_next(value: any) -> any = match value {
    s: CljSeq => match length(s.items) < 2 {
        true => clj_nil()
        false => clj_rest(value)
    }
    _ => clj_seqOrNil(listDrop(clj_itemsOf(value), 1))
}
fn clj_seqOrNil(items: List<any>) -> any = match length(items) {
    0 => clj_nil()
    _ => clj_sequence(items)
}
fn clj_vec(value: any) -> any = clj_vector(clj_itemsOf(value))
fn clj_reversed(value: any) -> any = clj_listOf(listReverse(clj_itemsOf(value)))
fn clj_concat(parts: any) -> any =
    clj_sequence(foldList(clj_itemsOf(parts), [], |out: List<any>, part| => listConcat(out, clj_itemsOf(part))))
fn clj_cons(item: any, value: any) -> any = CljSeq { items: listPrepend(clj_itemsOf(value), item), listed: clj_isNil(value) }
fn clj_takeItems(n: any, value: any) -> any = clj_sequence(listTake(clj_itemsOf(value), clj_whole64(n)))
fn clj_dropItems(n: any, value: any) -> any = clj_sequence(listDrop(clj_itemsOf(value), clj_atLeastZero(clj_whole64(n))))
fn clj_atLeastZero(n: int) -> int = match n < 0 {
    true => 0
    false => n
}
fn clj_whole64(value: any) -> int = match value {
    n: int => n
    _ => {
        let _ = clj_notA("an integer", value)
        0
    }
}
fn clj_subvec(value: any, from: any, to: any) -> any = {
    let items = clj_itemsOf(value)
    let start = clj_whole64(from)
    let end = clj_whole64(to)
    match start < 0 || end < start || end > length(items) {
        true => clj_outOfBounds()
        false => clj_vector(listDrop(listTake(items, end), start))
    }
}
fn clj_outOfBounds() -> any = clj_fail("IndexOutOfBoundsException", "Index out of bounds")
fn clj_nth(value: any, index: any) -> any = match value {
    _v: CljNil => clj_nil()
    text: string => match clj_whole64(index) < 0 || clj_whole64(index) >= clj_unitCount(text, 0, 0) {
        true => clj_outOfBounds()
        false => clj_unitAt(text, clj_whole64(index), clj_nil())
    }
    _ => match clj_itemsOf(value)[clj_whole64(index)] {
        Success { value: item } => item
        Error { message: _ } => clj_outOfBounds()
    }
}
fn clj_nthOr(value: any, index: any, other: any) -> any = match value {
    text: string => clj_unitAt(text, clj_whole64(index), other)
    _ => match clj_itemsOf(value)[clj_whole64(index)] {
        Success { value: item } => item
        Error { message: _ } => other
    }
}

// Maps and sets hold each entry under the text of its key, in the order it was added.

fn clj_table(pairs: List<any>) -> any = CljTable { entries: clj_tableFrom(pairs, 0, Map()) }
fn clj_tableFrom(pairs: List<any>, i: int, out: Map<string, CljPair>) -> Map<string, CljPair> = match i >= length(pairs) {
    true => out
    false => match wrapAdd(i, 1) == length(pairs) {
        true => {
            let _ = clj_fail("IllegalArgumentException", "No value supplied for key: ${clj_written(clj_at(pairs, i))}")
            out
        }
        false => clj_tableFrom(pairs, wrapAdd(i, 2), clj_withEntry(out, clj_at(pairs, i), clj_at(pairs, wrapAdd(i, 1))))
    }
}
fn clj_withEntry(entries: Map<string, CljPair>, key: any, val: any) -> Map<string, CljPair> = {
    let name = clj_keyText(key)
    mapSet(entries, name, CljPair { key: clj_keptKey(entries, name, key), val: val })
}
fn clj_keptKey(entries: Map<string, CljPair>, name: string, key: any) -> any = match mapGet(entries, name) {
    Success { value: held } => held.key
    Error { message: _ } => key
}
fn clj_setOf(items: List<any>) -> any = CljSet { members: foldList(items, Map(), |out: Map<string, any>, item| => clj_withMember(out, item)) }
// A map or set the program writes out: two equal keys are a mistake there, where `hash-map` and `set` take them.
fn clj_literalTable(pairs: List<any>) -> any = {
    let entries = clj_tableFrom(pairs, 0, Map())
    match wrapMul(mapLength(entries), 2) == length(pairs) {
        true => CljTable { entries: entries }
        false => clj_duplicateKey(pairs, 0, 2, Map())
    }
}
fn clj_literalSet(items: List<any>) -> any = {
    let built = clj_setOf(items)
    match clj_count(built) {
        size: int => match size == length(items) {
            true => built
            false => clj_duplicateKey(items, 0, 1, Map())
        }
        _ => built
    }
}
fn clj_duplicateText(key: any) -> string = match key {
    text: string => text
    _v: CljNil => "null"
    _ => clj_written(key)
}
fn clj_duplicateKey(items: List<any>, i: int, step: int, seen: Map<string, any>) -> any = {
    let key = clj_at(items, i)
    match mapContains(seen, clj_keyText(key)) || i >= length(items) {
        true => clj_fail("IllegalArgumentException", "Duplicate key: ${clj_duplicateText(key)}")
        false => clj_duplicateKey(items, wrapAdd(i, step), step, clj_withMember(seen, key))
    }
}
fn clj_withMember(members: Map<string, any>, item: any) -> Map<string, any> = {
    let name = clj_keyText(item)
    match mapContains(members, name) {
        true => members
        false => mapSet(members, name, item)
    }
}
fn clj_getOr(value: any, key: any, other: any) -> any = match value {
    t: CljTable => match mapGet(t.entries, clj_keyText(key)) {
        Success { value: found } => found.val
        Error { message: _ } => other
    }
    s: CljSet => match mapGet(s.members, clj_keyText(key)) {
        Success { value: found } => found
        Error { message: _ } => other
    }
    items: List<any> => match key {
        i: int => match items[i] {
            Success { value: found } => found
            Error { message: _ } => other
        }
        _ => other
    }
    _v: string => match key {
        _w: int => clj_nthOr(value, key, other)
        _ => other
    }
    _ => other
}
fn clj_hasKey(value: any, key: any) -> any = match value {
    t: CljTable => mapContains(t.entries, clj_keyText(key))
    s: CljSet => mapContains(s.members, clj_keyText(key))
    _v: CljNil => false
    items: List<any> => match key {
        i: int => i >= 0 && i < length(items)
        _ => false
    }
    _ => clj_fail("IllegalArgumentException", "contains? not supported on ${clj_written(value)}")
}
fn clj_assoc(value: any, key: any, val: any) -> any = match value {
    t: CljTable => CljTable { entries: clj_withEntry(t.entries, key, val) }
    _v: CljNil => clj_table([key, val])
    items: List<any> => match key {
        i: int => match i >= 0 && i < length(items) {
            true => clj_vector(listConcat(listAppend(listTake(items, i), val), listDrop(items, wrapAdd(i, 1))))
            false => match i == length(items) {
                true => clj_vector(listAppend(items, val))
                false => clj_outOfBounds()
            }
        }
        _ => clj_fail("IllegalArgumentException", "Key must be integer")
    }
    _ => clj_notA("a map or a vector", value)
}
fn clj_dissoc(value: any, key: any) -> any = match value {
    t: CljTable => CljTable { entries: mapRemove(t.entries, clj_keyText(key)) }
    _v: CljNil => value
    _ => clj_notA("a map", value)
}
fn clj_disj(value: any, item: any) -> any = match value {
    s: CljSet => CljSet { members: mapRemove(s.members, clj_keyText(item)) }
    _v: CljNil => value
    _ => clj_notA("a set", value)
}
fn clj_conj(value: any, item: any) -> any = match value {
    items: List<any> => clj_vector(listAppend(items, item))
    s: CljSeq => CljSeq { items: listPrepend(s.items, item), listed: s.listed }
    _v: CljNil => clj_listOf([item])
    s: CljSet => CljSet { members: clj_withMember(s.members, item) }
    t: CljTable => match item {
        more: CljTable => CljTable { entries: foldList(mapValues(more.entries), t.entries, |out, pair| => clj_withEntry(out, pair.key, pair.val)) }
        _v: CljNil => value
        pair: List<any> => match length(pair) {
            2 => CljTable { entries: clj_withEntry(t.entries, clj_at(pair, 0), clj_at(pair, 1)) }
            _ => clj_fail("IllegalArgumentException", "Vector arg to map conj must be a pair")
        }
        _ => clj_notA("a map entry", item)
    }
    _ => clj_notA("a collection", value)
}
fn clj_onEntries(value: any, pick: fn(CljPair) -> any) -> any = match value {
    t: CljTable => clj_seqOrNil(mapList(mapValues(t.entries), pick))
    _ => match length(clj_itemsOf(value)) {
        0 => clj_nil()
        _ => clj_notA("a map", value)
    }
}
fn clj_keys(value: any) -> any = clj_onEntries(value, |pair| => pair.key)
fn clj_vals(value: any) -> any = clj_onEntries(value, |pair| => pair.val)
"#;
