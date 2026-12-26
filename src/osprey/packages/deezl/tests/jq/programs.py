"""jq programs that nobody has seen, each with its input: a few steps that mostly fit the values they meet, and one in eight with a
letter, a word or a bracket lost, doubled or swapped. `made(seed, count)` gives pairs of a program and the JSON it reads."""
import json, random, string

WORDS = ["a", "b", "c", "id", "name", "tags", "x y", "é", ""]
TEXTS = ["", "a", "abc", "ab,cd", "A b", "3", "-1.5", "2015-03-05T23:51:47Z", "é😀z", "x\ty", 'say "hi"', "null", "a1b22c333"]
PLAIN = ["length", "keys", "type", "add", "any", "all", "sort", "unique", "reverse", "min", "max", "tostring", "tojson", "not", "flatten",
         "floor", "sqrt", "ascii_downcase", "ascii_upcase", "explode", "to_entries", "paths", "first", "last", "tonumber", "abs", "ceil",
         "round", "transpose", "tostream", "values", "numbers", "strings", "arrays", "objects", "scalars", "iterables", "booleans", "nulls",
         "utf8bytelength", "keys_unsorted", "infinite", "nan", "isnan", "recurse", "..", ".[]?", "@json", "@text", "@csv", "@tsv", "@html",
         "@uri", "@sh", "@base64", "@base64d", "todate", "gmtime", "mktime", "fromdate", "fromjson", "from_entries", "implode", "combinations"]
WITH_FILTER = ["map({})", "select({})", "sort_by({})", "group_by({})", "unique_by({})", "min_by({})", "max_by({})", "any({})", "all({})",
               "map_values({})", "with_entries({})", "path({})", "del({})", "[{}]", "first({})", "isempty({})", "try {} catch .", "({})?",
               "walk({})", "[limit(3;{})]", "last({})", "pick({})", "paths({})", "to_entries|map({})", "[recurse({};. != null)|1]|length > 9",
               "reduce {} as $v (0;[.,$v])", "[foreach {} as $v (0;.+1;[$v,.])]", "label $out|{}|.,break $out", "INDEX({})", "IN({})"]
WITH_VALUE = ["has({})", "contains({})", "inside({})", "index({})", "rindex({})", "indices({})", "split({})", "join({})", "ltrimstr({})",
              "rtrimstr({})", "startswith({})", "endswith({})", "flatten({})", "range({})", "getpath([{}])", "setpath([{}];1)", "test({})",
              "[match({};\"g\").offset]", "sub({};\"-\")", "gsub({};\"<\\(.)>\")", "[scan({})]", "splits({})", "delpaths([[{}]])",
              "bsearch({})", "nth({})", "error({})", "strftime({})", "pow(.;{})", "ascii({})", "tojson|ltrimstr({})", "in({})", "implode?//{}"]
SETS = ["=", "|=", "+=", "-=", "*=", "/=", "%=", "//="]
SIGNS = ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">=", "and", "or", "//", ","]


class Writer:
    def __init__(self, dice):
        self.dice, self.names = dice, []

    def value(self, depth=2):
        dice = self.dice
        kind = dice.randrange(9 if depth else 6)
        if kind == 0: return dice.choice([None, True, False])
        if kind in (1, 2): return dice.choice([0, 1, 2, 3, -1, 10, 1.5, -2.25, 100000, 1425599507, 0.1, 1e17])
        if kind in (3, 4, 5): return dice.choice(TEXTS)
        if kind in (6, 7): return [self.value(depth - 1) for _ in range(dice.randrange(5))]
        return {dice.choice(WORDS): self.value(depth - 1) for _ in range(dice.randrange(4))}

    def literal(self): return json.dumps(self.value(1), ensure_ascii=self.dice.random() < 0.3)

    def path(self):
        step = lambda: self.dice.choice([".a", ".b", ".id", ".name", ".tags", '."x y"', ".[0]", ".[-1]", ".[1:]", ".[:2]", ".[]", ".[]?", ".a?",
                                         f'.[{self.literal()}]', ".[1:3]", '["a"]', "[0]", "[]", "[.[0]?]"])
        text = step()
        text = text if text.startswith(".") else "." + text
        for _ in range(self.dice.choice([0, 0, 1, 2])): text += step()
        return text

    def part(self, depth):
        dice, more = self.dice, lambda: self.pipe(depth - 1)
        kind = dice.randrange(17 if depth > 0 else 5)
        if kind <= 1: return self.path()
        if kind == 2: return self.literal()
        if kind == 3: return dice.choice(PLAIN)
        if kind == 4: return dice.choice(self.names) if self.names else "."
        if kind <= 6: return dice.choice(WITH_FILTER).replace("{}", more())
        if kind <= 8: return dice.choice(WITH_VALUE).replace("{}", self.literal())
        if kind <= 10: return f"{self.part(depth - 1)} {dice.choice(SIGNS)} {self.part(depth - 1)}"
        if kind == 11: return f"({more()})"
        if kind == 12:
            tail = dice.choice([" end", f" else {more()} end", f" elif {self.part(0)} then {more()} else . end"])
            return f"if {self.part(depth - 1)} then {more()}{tail}"
        if kind == 13: return "{" + ", ".join(self.entry(depth) for _ in range(dice.randrange(1, 4))) + "}"
        if kind == 14: return f"{self.path()} {dice.choice(SETS)} {self.part(depth - 1)}"
        if kind == 15: return self.bound(depth)
        return '"' + dice.choice(["", "a ", "é:"]) + f"\\({more()})" + dice.choice(["", "!", f"-\\({self.part(0)})"]) + '"'

    def entry(self, depth):
        dice = self.dice
        worth = lambda: dice.choice([self.path(), self.literal(), f"({self.pipe(depth - 1)})", "1"])
        return dice.choice([lambda: "a", lambda: '"x y"', lambda: f"b: {worth()}", lambda: f'"id": {worth()}', lambda: f"({self.part(0)}): {worth()}",
                            lambda: f'"k\\({self.part(0)})": {worth()}', lambda: f"if: {worth()}"])()

    def bound(self, depth):
        dice, name = self.dice, "$" + self.dice.choice("xyz")
        kept = list(self.names)
        if dice.random() < 0.3:
            filter_ = "f" + dice.choice("gh")
            body = self.pipe(depth - 1)
            self.names = kept + [f"{filter_}({self.part(0)})"]
            text = f"def {filter_}(g): {body.replace(self.path(), 'g')}; {self.pipe(depth - 1)}"
        else:
            source = self.part(0)
            self.names = kept + [name]
            shape = dice.choice([name, name, f"[{name}]", f"{{a: {name}}}", f"[[{name}]] ?// {name}", f"{{{name}}}"])
            text = f"{source} as {shape} | {self.pipe(depth - 1)}"
        self.names = kept
        return f"({text})"

    def pipe(self, depth): return "|".join(self.part(depth) for _ in range(self.dice.choice([1, 1, 2, 3])))


def spoiled(text, dice):
    at = dice.randrange(len(text))
    return dice.choice([lambda: text[:at] + text[at + 1:], lambda: text[:at] + dice.choice("()[]{}|,;:.\"$@#?/=\\ 1a") + text[at:],
                        lambda: text[:at], lambda: text[:at] + text[at:at + 5] + text[at:], lambda: text[at:] + text[:at]])()


def made(seed, count):
    for number in range(count):
        dice = random.Random(f"{seed}/{number}")
        writer = Writer(dice)
        text = writer.pipe(dice.choice([1, 2, 2, 3]))
        text = spoiled(text, dice) if dice.random() < 0.125 else text
        if text.strip():
            yield text, json.dumps(writer.value(3), ensure_ascii=False)
