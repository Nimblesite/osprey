# canon.py: reduces a controller log to decisions. A refusal keeps its route, the set of conflicting track
# sections, the set of conflicting points, and whether the route was already set. Wording is not compared.
import re, sys
def canon_line(line):
    m = re.match(r'^(Granted|Released) (\S+)$', line)
    if m:
        return line
    m = re.match(r'^Refused (\S+?)(?::(.*))?$', line)
    if not m:
        return "UNRECOGNISED " + line
    name, rest = m.group(1), (m.group(2) or "")
    parts = []
    if "already set" in rest:
        parts.append("already")
    tracks = sorted({t.strip() for seg in re.findall(r'both need track ([^;]+)', rest) for t in seg.split(",") if t.strip()})
    points = sorted({p.strip() for seg in re.findall(r'points ([^;]+?) must be', rest) for p in seg.split(",") if p.strip()})
    return f"Refused {name} already={'yes' if 'already' in parts else 'no'} track={','.join(tracks)} points={','.join(points)}"
if __name__ == "__main__":
    for line in sys.stdin.read().splitlines():
        if line.strip():
            print(canon_line(line.strip()))
