# SPDX-License-Identifier: AGPL-3.0-or-later
"""Score Fl0wers' style choices against the hand labels.
usage: score.py <labels.json> <area>=<styles_report.json> ..."""
import sys, json, collections
lab = json.load(open(sys.argv[1]))
OK = {'ottoman_house': {'ottoman_house'}, 'kulliye': {'kulliye'}, 'mosque': {'mosque'},
      'modern': {'apartment', 'shop_apartment', 'generic', 'house', 'modern_tr'}}
HARM = {'ottoman_house': {'apartment', 'shop_apartment', 'house'}, 'kulliye': {'apartment', 'shop_apartment', 'house', 'ottoman_house'},
        'mosque': {'apartment', 'shop_apartment', 'house', 'ottoman_house'}, 'modern': {'mosque', 'kulliye'}}
tot = right = harm = 0; conf = collections.Counter()
for arg in sys.argv[2:]:
    area, rep = arg.split('=')
    got = {str(w['way']): w for w in json.load(open(rep))['buildings']}
    for way, truth in lab['areas'][area].items():
        if way == '530248239': continue
        g = got.get(way, {'style': '(no facade)'})
        tot += 1; s = g['style']
        right += s in OK[truth]; harm += s in HARM[truth]
        conf[(truth, s)] += 1
print(f'correct style {right}/{tot} = {100*right/tot:.0f}%, harmful {harm}/{tot}')
for (t, s), n in sorted(conf.items()): print(f'  {t:14s} -> {s:16s} {n}')
