# osprey: flavor=python
"""len() of a map read out of a list through unwrap_or is the map's own size
[BUILTIN-COLLECTION-LENGTH]. It compiled to osp_strlen on the map handle, an
out-of-bounds string read that printed 1 for an empty map."""

empties = [{}]
singles = [{"k": 7}]
pairs = [{"a": 1, "b": 2}]
hit_empty = unwrap_or(listGet(empties, 0), {"x": 1})
hit_single = unwrap_or(listGet(singles, 0), {})
hit_pair = unwrap_or(listGet(pairs, 0), {"x": 1})
miss_empty = unwrap_or(listGet(empties, 9), {})
miss_full = unwrap_or(listGet(pairs, 9), {"x": 1, "y": 2, "z": 3})
print(f"{len(hit_empty)} {mapKeys(hit_empty)} | {len(hit_single)} {mapKeys(hit_single)} | {len(hit_pair)} {len(mapKeys(hit_pair))} | {len(miss_empty)} {mapKeys(miss_empty)} | {len(miss_full)} {len(mapKeys(miss_full))}")
