"""Reads a collision_test .xsdat file and prints what each test shows.

usage: python3 -I tools/de-measure/read_results.py collide_default.xsdat
"""
import math
import struct
import sys
from collections import defaultdict

NAMES = {83: "villager", 74: "militia", 93: "spearman", 4: "archer", 38: "knight",
         448: "scout", 35: "ram", 280: "mangonel", 594: "sheep", 65: "deer"}
TESTS = {1: "overlap at start", 2: "walk through own idle unit", 3: "walk through enemy idle unit",
         4: "head-on", 5: "crowd of own units", 6: "mixed crowd", 7: "melee crowd",
         8: "work spots", 9: "animals", 10: "fire in a crowd"}


def read(path):
    b = open(path, "rb").read()
    o = 0

    def i32():
        nonlocal o
        v = struct.unpack_from("<i", b, o)[0]
        o += 4
        return v

    def f32():
        nonlocal o
        v = struct.unpack_from("<f", b, o)[0]
        o += 4
        return v

    magic, version = i32(), i32()
    assert magic == 0x434F4C31 and version == 1, (hex(magic), version)
    units, types, samples, marks, end = {}, {}, defaultdict(list), [], None
    while o < len(b):
        k = i32()
        if k == 1:
            test, uid, obj, player = i32(), i32(), i32(), i32()
            units[uid] = (test, obj, player)
        elif k == 2:
            obj = i32()
            types[obj] = dict(size_x=f32(), size_y=f32(), obstruction=f32(), friendly_scale=f32(), speed=f32())
        elif k == 3:
            t, uid, x, y, hp, target, action = i32(), i32(), f32(), f32(), f32(), i32(), f32()
            samples[uid].append((t, x, y, hp, target, action))
        elif k == 4:
            marks.append((i32(), i32(), i32()))
        elif k == 9:
            end = i32()
        else:
            raise ValueError(f"unknown record {k} at byte {o - 4}")
    return units, types, samples, marks, end


def at(samples, uid, t):
    """Position of a unit at the last sample at or before t."""
    best = None
    for s in samples[uid]:
        if s[0] <= t:
            best = s
    return best


def main(path):
    units, types, samples, marks, end = read(path)
    times = sorted({s[0] for v in samples.values() for s in v})
    steps = [b - a for a, b in zip(times, times[1:])]
    print(f"{len(units)} units, {len(times)} sample times, end {end} ms, "
          f"median step {sorted(steps)[len(steps) // 2] if steps else '?'} ms")
    print("\nunit types (read in game):")
    for obj, t in types.items():
        print(f"  {NAMES.get(obj, obj):9} size {t['size_x']:.3f} x {t['size_y']:.3f}  obstruction {t['obstruction']:g}  "
              f"friendly scale {t['friendly_scale']:g}  speed {t['speed']:g}")
    by_test = defaultdict(list)
    for uid, (test, obj, player) in units.items():
        by_test[test].append(uid)
    last = times[-1] if times else 0
    for test, uids in sorted(by_test.items()):
        print(f"\n== test {test}: {TESTS.get(test, '?')}")
        # closest pair at the end, with the sum of their sizes for comparison
        ends = {u: at(samples, u, last) for u in uids if at(samples, u, last)}
        pairs = []
        us = sorted(ends)
        for i, a in enumerate(us):
            for c in us[i + 1:]:
                d = math.dist(ends[a][1:3], ends[c][1:3])
                ra = types.get(units[a][1], {}).get("size_x", 0)
                rc = types.get(units[c][1], {}).get("size_x", 0)
                pairs.append((d, a, c, ra + rc))
        pairs.sort()
        for d, a, c, rsum in pairs[:6]:
            ta, tc = units[a], units[c]
            rel = "own" if ta[2] == tc[2] else "enemy"
            print(f"  closest at end: {NAMES.get(ta[1], ta[1])}(p{ta[2]}) - {NAMES.get(tc[1], tc[1])}(p{tc[2]}) "
                  f"{rel}: {d:.3f} tiles (sum of sizes {rsum:.2f})")
        # how far each unit moved from start
        for u in us[:30]:
            s0, s1 = samples[u][0], ends[u]
            moved = math.dist(s0[1:3], s1[1:3])
            print(f"  unit {u} {NAMES.get(units[u][1], units[u][1])}(p{units[u][2]}): "
                  f"({s0[1]:.2f},{s0[2]:.2f}) -> ({s1[1]:.2f},{s1[2]:.2f}) moved {moved:.2f}, hp {s1[3]:g}, target {s1[4]}")


if __name__ == "__main__":
    main(sys.argv[1])
