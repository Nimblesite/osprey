"""What Beancount itself finds in a ledger, in the words of the Osprey program: every lot that every account holds at the end, and every
mistake with its line. Usage: python3 oracle.py PROGRAM (needs `pip install beancount`)."""
import re, sys
from collections import defaultdict, namedtuple
from decimal import Decimal

from beancount import loader
from beancount.core import data, inventory

# what Beancount's own reader cannot go on from, or leaves a whole transaction out for, is refused at the first place
UNREADABLE = r"syntax error|Invalid token|Too many strings|Pipe symbol"
DAY = r"day is out of range|month must be in|year .* is out of range"
NUMBER = "a number or a day in it is not right"

Padded = namedtuple("Padded", "account counted")


def digits(number):
    text = format(Decimal(number), "f")
    text = text.rstrip("0").rstrip(".") if "." in text else text
    return "0" if text in ("-0", "") else text


def amounts(text):
    """`-1.50 USD, 2 EUR` as `-1.5 USD and 2 EUR`, in the order of the money."""
    found = re.findall(r"(-?[\d.]+(?:E[-+]?\d+)?) ([^ ,]+)(?: \{[^}]*\})?", text)
    return " and ".join(f"{digits(number)} {money}" for number, money in sorted(found, key=lambda one: one[1]))


# each mistake by the words Beancount has for it. Where {1} is not enough, a function gets the match and what Beancount says it is about
SAID = [
    (r"Transaction does not balance: \((.*)\)$", lambda m, _: f"the transaction is off by {amounts(m[1])}"),
    (r"Invalid reference to unknown account '(.*)'", lambda m, _: f"{m[1]} is never opened"),
    (r"Invalid reference to inactive account '(.*)'", lambda m, _: f"{m[1]} is not open on that day"),
    (r"Invalid currency (\S+) for account '(.*)'", lambda m, _: f"{m[2]} is not for {m[1]}"),
    (r"Invalid currency '(\S+)' for Balance", lambda m, of: f"{of.account} is not for {m[1]}"),
    (r"Duplicate open directive for (.*)", lambda m, _: f"{m[1]} is opened twice"),
    (r"Duplicate close directive for (.*)", lambda m, _: f"{m[1]} is closed twice"),
    (r"Unopened account (.*) is being closed", lambda m, _: f"{m[1]} is closed but was never open"),
    (r"Duplicate balance assertion", lambda m, of: f"{of.account} is counted twice on one day, with different results"),
    (r"Duplicate commodity directives for '(.*)'", lambda m, _: f"{m[1]} is described twice"),
    (r"Unused Pad entry", lambda m, _: "the pad has nothing to fill"),
    (r"Attempt to pad an entry with cost for balance", lambda _, of: f"{of.account} holds {of.counted} at cost and cannot be padded"),
    (r"Balance failed for '(.*)': expected (\S+) (\S+) != accumulated (\S+) ", lambda m, _: f"{m[1]} holds {digits(m[4])} {m[3]}, not {digits(m[2])} {m[3]}"),
    (r"Failed to categorize posting", lambda m, _: "nothing says what one line is counted in"),
    (r"Could not resolve units currency", lambda m, _: "nothing says what the units of one line are"),
    (r"You may not have more than one auto-posting", lambda m, _: "more than one line leaves its amount open"),
    (r"Too many missing numbers for currency group '(.*)'", lambda m, _: f"more than one amount in {m[1]} is left out"),
    (r"Cannot infer price for postings with units held at cost", lambda m, _: "the price of a lot that is sold does not follow from the rest"),
    (r"Cost is negative", lambda m, _: "a cost is below zero"),
    (r"Amount is zero", lambda m, _: "no units are bought"),
    (r'Ambiguous matches for "\S+ (\S+) ', lambda m, _: f"more than one lot of {m[1]} fits"),
    (r'Not enough lots to reduce "\S+ (\S+) ', lambda m, _: f"there is not that much {m[1]} to take out"),
    (r"No position matches .*?units=\S+ ([^,]+),", lambda m, _: f"there is no such lot of {m[1]}"),
    (r"AVERAGE method is not supported", lambda m, _: "the AVERAGE method is not supported"),
    (r"Negative prices are not allowed", lambda m, _: "a price is below zero"),
    (r"Total price on a posting without units", lambda m, _: "a price for all needs to know how many"),
    (r"Cost and price currencies must match", lambda m, _: "the cost and the price are in different money"),
    (r"Duplicate cost", lambda m, _: "a cost is given twice"),
    (r"Duplicate label", lambda m, _: "a cost has two labels"),
    (r"Duplicate date", lambda m, _: "a cost has two dates"),
    (r"Cost merging is not supported", lambda m, _: "lots cannot be merged"),
    (r"Per-unit cost may not be specified", lambda m, _: "a cost for one unit stands among the costs for all"),
    (r"Invalid booking method: (.*)", lambda m, _: f"there is no way of booking called {m[1]}"),
    (r"Invalid account name: (.*)", lambda m, _: f"{m[1]} does not begin with one of the 5 kinds of account"),
    (r"Invalid option: '(.*)'", lambda m, _: f"there is no option `{m[1]}`"),
    (r"Error for option '(\w+)': '(.*)'", lambda m, _: f"the option {m[1]} cannot be `{m[2]}`"),
    (r"Tags or links not allowed after first Posting", lambda m, _: "a tag comes after the first line with money"),
    (r"Attempting to pop absent tag: '(.*)'", lambda m, _: f"`#{m[1]}` is taken back but was never set"),
    (r"Unbalanced (?:pushed )?tag: '(.*)'", lambda m, _: f"`#{m[1]}` is set and never taken back"),
    (r"Error importing \"(.*?)\"", lambda m, _: f"the plugin {m[1]} is a Python program and does not run here"),
    (r"unexpected INDENT", lambda m, _: "an indented line belongs to nothing"),
    (DAY, lambda m, day: "there is no such day" if day else NUMBER),
    (r"Invalid number format", lambda m, _: NUMBER)]
# these are about one line of a transaction, and the Osprey program says the line where the transaction begins
ABOUT_ALL = r"categorize|resolve units|auto-posting|missing numbers|Cannot infer|Cost is|Amount is|Invalid account name|Invalid number|out of range|month must"


def is_remark(line):
    return line.strip().startswith(";")


def in_our_words(error, about):
    for pattern, say in SAID:
        found = re.search(pattern, error.message, re.S)
        if found:
            return say(found, about)
    raise ValueError(f"no words for: {error.message}")


def answer(text):
    entries, errors, options = loader.load_string(text)
    errors = [one for one in errors if type(one).__name__ != "DocumentError"]
    lines = text.split("\n")
    # a line that ends too early is a mistake of that line, not of the next one
    broken = [one.source["lineno"] - ("unexpected EOL" in one.message) for one in errors if re.search(UNREADABLE, one.message) and not is_remark(lines[min(one.source["lineno"], len(lines)) - 1])]
    if any(re.fullmatch(r"Invalid token: '[A-Z]'", one.message) for one in errors):
        raise ArithmeticError("a money of one letter counts for Beancount only when a space follows it")
    if any(re.search(DAY, one.message) and lines[one.source["lineno"] - 2].strip() for one in errors):
        raise ArithmeticError("a day that does not exist costs Beancount what stands right before it as well")
    if broken:
        return f"refused\nLine {min(broken)},"
    held = defaultdict(inventory.Inventory)
    for entry in entries:
        for posting in entry.postings if isinstance(entry, data.Transaction) else []:
            # Beancount forgets the day of a lot when it works out how many units there are
            if posting.cost and posting.cost.date is None:
                posting = posting._replace(cost=posting.cost._replace(date=entry.date))
            held[posting.account].add_position(posting)
    rows = []
    for account, lots in held.items():
        for lot in lots:
            cost = lot.cost
            named = f', "{cost.label}"' if cost and cost.label else ""
            rest = f" {{{digits(cost.number)} {cost.currency}, {cost.date}{named}}}" if cost else ""
            rows.append((account, lot.units.currency, rest, digits(lot.units.number)))
    wide, long = [max((len(row[i]) for row in rows), default=0) for i in (0, 3)]
    faults = set()
    for error in errors:
        line = error.source.get("lineno") or 0
        plugin = re.match(r'Error importing "(.*?)"', error.message)
        if plugin:  # Beancount gives no line for it
            line = next(i for i, text_ in enumerate(lines, 1) if text_.startswith(f'plugin "{plugin[1]}"'))
        begins = lines[line - 1][:1].isdigit()
        if re.search(ABOUT_ALL, error.message):
            while line > 0 and not lines[line - 1][:1].isdigit():
                line -= 1
        about = error.entry or begins
        if isinstance(about, data.Pad):  # Beancount names the pad, and on its line in the file stands the balance: its money comes last
            about = Padded(about.account, lines[line - 1].split(";")[0].split()[-1])
        faults.add((line, in_our_words(error, about)))
    title = [options["title"], ""] if 'option "title"' in text else []
    told = [f"{account:{wide}}  {number:>{long}} {money}{rest}" for account, money, rest, number in sorted(rows)]
    return "\n".join(title + told + (["", "Mistakes:"] if faults else []) + [f"Line {line}: {said}." for line, said in sorted(faults)])


if __name__ == "__main__":
    print(answer(open(sys.argv[1], encoding="utf-8").read()))
