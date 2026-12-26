# Independent expectation for an RLE automaton program. Shares no code with Deezl or the Osprey runtime.
import re
from collections import Counter

HEAD = re.compile(r'^x\s*=\s*(\d+)\s*,\s*y\s*=\s*(\d+)\s*,\s*rule\s*=\s*B([0-8]+)/S([0-8]+)\s*$')
AFTER_STOP = "Cells come after the pattern's !. Remove them or move the ! to the end."
NO_STOP = "The pattern has no closing !. End it with ! after its last row."

def lines_of(text):
    return [l.strip() for l in text.splitlines() if l.strip() and not l.lstrip().startswith('#')]

def parse(text):
    ls = lines_of(text)
    head = HEAD.match(ls[0])
    if not head:
        raise ValueError('header')
    w, h, born, surv = int(head.group(1)), int(head.group(2)), head.group(3), head.group(4)
    body, rest = [], ls[1:]
    while rest and not rest[0].startswith('run'):
        body.append(rest.pop(0))
    if not rest or not rest[0].startswith('run'):
        raise ValueError('run')
    gens = int(re.fullmatch(r'run (\d+)', rest[0]).group(1)); rest.pop(0)
    every = int(re.fullmatch(r'show every (\d+)', rest[0]).group(1)); rest.pop(0)
    if rest:
        raise ValueError('extra')
    tokens = []
    for tok in re.finditer(r'(\d*)([bo$!])', ''.join(body)):
        n = int(tok.group(1) or 1); c = tok.group(2)
        tokens.append({'b': ('dead', n), 'o': ('alive', n), '$': ('nl', n), '!': ('stop', 0)}[c])
    return dict(w=w, h=h, born=born, surv=surv, tokens=tokens, gens=gens, every=every)

def runtime_problem(tokens, w, h):
    """The same walk the runtime makes, in the same order: the first problem wins."""
    row = number = 0; closed = False
    for kind, n in tokens:
        if closed:
            return AFTER_STOP
        if kind in ('dead', 'alive'):
            row += n
        elif kind == 'nl':
            if row > w:
                return f"Row {number} is {row} cells wide, but the header says x = {w}. Make every row no wider than x."
            row = 0; number += n
        else:
            closed = True
            if row > w:
                return f"Row {number} is {row} cells wide, but the header says x = {w}. Make every row no wider than x."
            if number + 1 > h:
                return f"The pattern uses {number + 1} rows, but the header says y = {h}. Make it no taller than y."
    return '' if closed else NO_STOP

def cells_of(tokens):
    cells, x, y = set(), 0, 0
    for kind, n in tokens:
        if kind == 'dead': x += n
        elif kind == 'alive':
            for i in range(n): cells.add((x + i, y))
            x += n
        elif kind == 'nl': y += n; x = 0
        else: break
    return cells

def step(live, born, surv):
    cnt = Counter()
    for (x, y) in live:
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                if dx or dy: cnt[(x + dx, y + dy)] += 1
    cands = set(cnt) | set(live)  # a live cell with no neighbours is still a candidate
    return {p for p in cands if (cnt.get(p, 0) in surv if p in live else cnt.get(p, 0) in born)}

def expected(text):
    """('refused', [messages]) when the program must be refused, or ('ran', exact output lines)."""
    p = parse(text)
    born = {int(c) for c in p['born']}; surv = {int(c) for c in p['surv']}
    msgs = []
    for kind, n in p['tokens']:
        if kind in ('dead', 'alive') and n > p['w']:
            msgs.append(f"A run of {n} {'live ' if kind == 'alive' else ''}cells is wider than x = {p['w']}, so a row is longer than the header says.")
    if p['every'] < 1:
        msgs.append(f"show every {p['every']} must be at least 1, or nothing is shown.")
    if msgs:
        return 'refused', msgs
    problem = runtime_problem(p['tokens'], p['w'], p['h'])
    if problem:
        return 'refused-runtime', [problem]
    out = [f"rule B{p['born']}/S{p['surv']} in a {p['w']} x {p['h']} box"]
    cells = cells_of(p['tokens'])
    for g in range(p['gens'] + 1):
        out.append(f"gen {g}: {len(cells)} alive")
        if g % p['every'] == 0:
            if cells:
                xs = [c[0] for c in cells]; ys = [c[1] for c in cells]
                for y in range(min(ys), max(ys) + 1):
                    out.append(''.join('o' if (x, y) in cells else '.' for x in range(min(xs), max(xs) + 1)))
        else:
            out.append('')
        if g < p['gens']:
            cells = step(cells, born, surv)
    out.append(f"finished after {p['gens']} generations")
    return 'ran', out
