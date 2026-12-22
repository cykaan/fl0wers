# SPDX-License-Identifier: MIT OR Apache-2.0
"""Does a height measured from above tell a block of flats from an old house in a historic
quarter? The storeys the map gives are the answer key; the build does not see them.

    python3 gem_levels.py --strip kadikoy.osm kadikoy_bare.osm
    fl0wers build kadikoy_bare.osm --height-grid auto --styles-report on.json -o /dev/null
    fl0wers build kadikoy_bare.osm --height-grid auto --no-guessed-styles --styles-report off.json -o /dev/null
    python3 quarter_heights.py kadikoy.osm off.json on.json [more areas, three files each]

Counts the buildings the historic-quarter rule takes (ottoman_house by "historic quarter" with
guesses off): 4 storeys or more should not be an old house, 3 or fewer should."""
import json
import re
import sys


def main(files):
    n = before = after = wrong = changed = taken = 0
    for osm, off, on in zip(files[::3], files[1::3], files[2::3]):
        text = open(osm, encoding="utf8").read()
        levels = {}
        for m in re.finditer(r'<way id="(\d+)"[^>]*>(.*?)</way>', text, re.S):
            lv = re.search(r'k="building:levels" v="([\d.]+)"', m[2])
            if lv and 'k="building"' in m[2]:
                levels[int(m[1])] = float(lv[1])
        new = {b["way"]: b["style"] for b in json.load(open(on))["buildings"]}
        a = [0, 0]
        for b in json.load(open(off))["buildings"]:
            if b["style"] != "ottoman_house" or not b["reason"].startswith("historic quarter"):
                continue
            w = b["way"]
            old_now = new.get(w) == "ottoman_house"
            a[0] += 1
            a[1] += not old_now
            if levels.get(w, 0) < 1:
                continue
            low = levels[w] < 4
            n += 1
            before += low
            after += low == old_now
            wrong += low and not old_now
        taken += a[0]
        changed += a[1]
        print(f"{osm}: {a[0]} old houses by the quarter alone, {a[1]} now blocks of flats")
    print(f"{taken} buildings, {changed} changed; {n} with mapped storeys: "
          f"right {before / max(1, n):.0%} -> {after / max(1, n):.0%}, "
          f"{wrong} low ones now drawn as blocks")


if __name__ == "__main__":
    main(sys.argv[1:])
