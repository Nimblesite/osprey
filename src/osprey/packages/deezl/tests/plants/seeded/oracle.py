# Independent oracle: reads an L-system program text and computes the SVG line coordinates
# from the book's semantics (Prusinkiewicz & Lindenmayer 1990): parallel rewriting, F draws,
# f moves, + and - turn by the angle, [ pushes and ] pops. Shares no code with Deezl.
# Canvas: the bounding box of every visited point (origin included), 760 px drawn inside a 20 px margin, y up.
import math, sys

def parse(text):
    axiom, angle, steps, rules = "", None, None, {}
    for raw in text.splitlines():
        line = raw.split("//")[0].strip()
        if not line:
            continue
        if line.startswith("axiom "):
            axiom = line[6:].strip()
        elif line.startswith("angle "):
            angle = float(line[6:].strip())
        elif line.startswith("steps "):
            steps = int(line[6:].strip())
        else:
            head, body = line.split("->")
            rules[head.strip()] = body.strip()
    return axiom, angle, steps, rules

def expand(axiom, rules, steps):
    s = axiom
    for _ in range(steps):
        s = "".join(rules.get(c, c) for c in s)
    return s

def coords(text):
    axiom, angle, steps, rules = parse(text)
    s = expand(axiom, rules, steps)
    x, y, h = 0.0, 0.0, 90.0
    stack, visits, segs = [], [(0.0, 0.0)], []
    for c in s:
        if c in "Ff":
            nx = x + math.cos(math.radians(h)) * 1.0
            ny = y + math.sin(math.radians(h)) * 1.0
            if c == "F":
                segs.append((x, y, nx, ny))
            x, y = nx, ny
            visits.append((x, y))
        elif c == "+":
            h += angle
        elif c == "-":
            h -= angle
        elif c == "[":
            stack.append((x, y, h))
        elif c == "]" and stack:
            x, y, h = stack.pop()
    left = min(p[0] for p in visits + [(0.0, 0.0)])
    right = max(p[0] for p in visits + [(0.0, 0.0)])
    bottom = min(p[1] for p in visits + [(0.0, 0.0)])
    top = max(p[1] for p in visits + [(0.0, 0.0)])
    scale = 760.0 / max(right - left, top - bottom, 1.0)
    px = lambda v: 20.0 + (v - left) * scale
    py = lambda v: 20.0 + (top - v) * scale
    return [(px(a), py(b), px(c), py(d)) for a, b, c, d in segs]

if __name__ == "__main__":
    for x1, y1, x2, y2 in coords(open(sys.argv[1]).read()):
        print(f"{x1:.9f} {y1:.9f} {x2:.9f} {y2:.9f}")
