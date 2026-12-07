# SPDX-License-Identifier: AGPL-3.0-or-later
"""Hold-out test: can Fl0wers tell a building's kind from its shape and surroundings?

usage: holdout.py <fl0wers binary> <area.osm> [<area.osm> ...]

Buildings whose type the map already gives (building=industrial, apartments, office, ...) are
the answer key. A copy of the map is written with those types erased (building=yes), Fl0wers
builds it, and its style choice is compared with the erased type. Storey counts and other tags
stay; names are erased too, since they often give the type away.
"""
import sys, os, json, subprocess, tempfile, collections
import xml.etree.ElementTree as ET

# erased type -> answer class
CLASS = {
    'industrial': 'industrial', 'warehouse': 'industrial', 'manufacture': 'industrial',
    'apartments': 'apartment', 'residential': 'apartment', 'dormitory': 'apartment',
    'office': 'office', 'commercial': 'commercial', 'retail': 'commercial', 'supermarket': 'commercial',
    'house': 'house', 'detached': 'house', 'semidetached_house': 'house', 'terrace': 'house',
    'school': 'public', 'hospital': 'public', 'university': 'public', 'government': 'public',
    'public': 'public', 'civic': 'public', 'college': 'public', 'kindergarten': 'public',
}
# styles that count as right for each class
OK = {
    'industrial': {'industrial'},
    'apartment': {'apartment', 'shop_apartment', 'toki_block'},
    'office': {'office_tower', 'office', 'commercial'},
    'commercial': {'commercial', 'mall', 'office', 'office_tower', 'shop_apartment'},
    'house': {'house', 'gecekondu'},
    'public': {'public'},
}
# clearly wrong-looking choices (a house drawn as a factory, a factory with balconies, ...)
HARM = {
    'industrial': {'apartment', 'shop_apartment', 'house', 'ottoman_house', 'toki_block', 'gecekondu'},
    'apartment': {'industrial', 'ottoman_house', 'mosque', 'kulliye'},
    'office': {'house', 'ottoman_house', 'gecekondu', 'industrial'},
    'commercial': {'house', 'ottoman_house', 'gecekondu'},
    'house': {'industrial', 'office_tower', 'mall', 'toki_block'},
    'public': {'ottoman_house', 'gecekondu'},
}
ERASE = ('name', 'name:', 'operator', 'brand', 'shop', 'office', 'amenity', 'industrial', 'healthcare')


def main():
    fl, areas = sys.argv[1], sys.argv[2:]
    tot = right = harm = 0
    per = collections.defaultdict(lambda: [0, 0, 0])
    conf = collections.Counter()
    tmp = tempfile.mkdtemp()
    for osm in areas:
        tree = ET.parse(osm)
        truth = {}
        for w in tree.getroot().iter('way'):
            tags = {t.get('k'): t for t in w.findall('tag')}
            b = tags.get('building')
            if b is None or b.get('v') not in CLASS:
                continue
            truth[w.get('id')] = CLASS[b.get('v')]
            b.set('v', 'yes')
            erase = ERASE + (('building:levels', 'height', 'roof:levels') if os.environ.get('FL0WERS_ERASE_LEVELS') else ())
            for k, t in tags.items():
                if k.startswith(erase):
                    w.remove(t)
        name = os.path.basename(osm).split('.')[0]
        p = os.path.join(tmp, name + '.osm')
        tree.write(p, encoding='utf-8')
        rep = os.path.join(tmp, name + '.json')
        extra = os.environ.get('FL0WERS_EXTRA', '').split()
        subprocess.run([fl, 'build', p, '-o', os.path.join(tmp, name + '.glb'), '--styles-report', rep] + extra,
                       check=True, capture_output=True)
        got = {str(x['way']): x['style'] for x in json.load(open(rep))['buildings']}
        a = [0, 0, 0]
        for way, cls in truth.items():
            s = got.get(way, '(none)')
            ok, bad = s in OK[cls], s in HARM[cls]
            tot += 1; right += ok; harm += bad
            a[0] += 1; a[1] += ok; a[2] += bad
            per[cls][0] += 1; per[cls][1] += ok; per[cls][2] += bad
            conf[(cls, s)] += 1
        print(f'{name:24s} {a[1]:4d}/{a[0]:<4d} = {100 * a[1] / max(a[0], 1):3.0f}%  harmful {a[2]}')
    print(f'{"ALL":24s} {right:4d}/{tot:<4d} = {100 * right / max(tot, 1):3.0f}%  harmful {harm}')
    print('by kind:')
    for c, (n, r, h) in sorted(per.items()):
        print(f'  {c:11s} {r:4d}/{n:<4d} = {100 * r / n:3.0f}%  harmful {h}')
    print('what each kind was drawn as:')
    for (c, s), n in sorted(conf.items()):
        print(f'  {c:11s} -> {s:16s} {n}')


if __name__ == '__main__':
    main()
