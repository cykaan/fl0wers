"""Turn raw facade detections into evidence Fl0wers can use:
- keep only trustworthy facades (>= 2 storeys with >= 3 windows each),
- complete the window grid (columns seen on >= 2 storeys are applied to every storey),
- estimate storey count per building from the highest window row,
- store wall endpoints in lat/lon so Fl0wers can match its own wall segments."""
import sys, json, math
sys.path.insert(0, '/home/claude/scripts/pilot')
import numpy as np
from geo import load_buildings, facades, LAT0, LON0, KX, KY

OUT = '/home/claude/pilot/'
ev = json.load(open(OUT + (sys.argv[1] if len(sys.argv) > 1 else 'facade_evidence.json')))
B = {b['id']: b for b in load_buildings(OUT + 'pilot.osm')}

def latlon(p):
    return [round(LAT0 + p[1] / KY, 8), round(LON0 + p[0] / KX, 8)]

def cluster(vals, tol):
    groups = []
    for v in sorted(vals):
        if groups and v - groups[-1][-1] <= tol:
            groups[-1].append(v)
        else:
            groups.append([v])
    return groups

WM = json.load(open(OUT + 'wallmeasure.json'))
def relief_of(key, L):
    return [{'u0': round(r['s0'] / L, 4), 'u1': round(min(r['s1'], L) / L, 4), 'z0': r['z0'], 'z1': r['z1'], 'depth': r['depth']} for r in WM.get(key, {}).get('relief', [])]

out = {'source': 'Mapillary street-level imagery (CC BY-SA 4.0); detections by Fl0wers pilot', 'facades': [], 'buildings': {}}
kept = 0
for key, e in ev.items():
    rows = [s for s in e['storeys'] if s['windows'] >= 3]
    bal = [{'u': b['u'], 'z': b['z'], 'w': b.get('w', 2.4), 'glazed': b['glazed']} for b in e.get('balconies', [])]
    if len(rows) < 2:
        rel = relief_of(key, e['len_m'])
        if (bal or rel) and e.get('plane') == 'measured':
            b = B[e['way']]; f = [x for x in facades(b, 5.0) if x['i'] == e['edge']][0]
            out['facades'].append({'way': e['way'], 'edge_index_hint': e['edge'], 'a': latlon(f['a']), 'b': latlon(f['b']), 'storeys': [],
                                   'balconies': bal, 'relief': rel, 'anchored': bool(e.get('anchored')), 'pano': e['pano'], 'photographer': e['photographer']})
            print(f"{key}: balconies only ({len(bal)}), anchored={e.get('anchored')}")
        continue
    # registration check: on a correctly rectified wall a storey's windows sit on a level line
    slopes = []
    for s_ in rows:
        x = np.array(s_['u']) * e['len_m']; z = np.array(s_['zc'])
        if len(x) >= 3 and np.ptp(x) > 2:
            slopes.append(abs(np.polyfit(x, z, 1)[0]))
    if slopes and float(np.median(slopes)) > 0.05:
        print(f"{key}: rejected, storeys not level (slope {np.median(slopes):.3f}) -> photo and map disagree")
        continue
    L = e['len_m']
    # columns: cluster window centres across rows (tolerance ~0.8 m)
    all_u = [u for s in rows for u in s['u']]
    cols = cluster(all_u, 0.8 / L)
    seen_in = [len({i for i, s in enumerate(rows) for u in s['u'] if min(abs(u - c) for c in g) < 1e-9}) for g in cols]
    columns = [round(float(np.mean(g)), 4) for g, n in zip(cols, seen_in) if n >= 2]
    if len(columns) < 2:
        continue
    # a real storey has windows in at least half of the columns (drops shop glazing and roof clutter)
    tol = 0.8 / L
    def coverage(s):
        return sum(1 for c in columns if any(abs(u - c) < tol for u in s['u']))
    rows = [s for s in rows if coverage(s) >= max(3, 0.5 * len(columns))]
    if len(rows) < 2:
        continue
    win_w = float(np.median([s['win_w'] for s in rows]))
    win_h = float(np.median([s['win_h'] for s in rows]))
    storeys = [{'z': s['z'], 'u': columns, 'detected': s['windows'], 'columns_seen': coverage(s)} for s in sorted(rows, key=lambda s: s['z'])]
    b = B[e['way']]
    f = [x for x in facades(b, 5.0) if x['i'] == e['edge']][0]
    out['facades'].append({
        'way': e['way'], 'edge_index_hint': e['edge'], 'a': latlon(f['a']), 'b': latlon(f['b']),
        'storeys': storeys, 'win_w': round(win_w, 2), 'win_h': round(win_h, 2),
        'shopfront': e['shopfront'], 'pano': e['pano'], 'photographer': e['photographer'],
        'anchored': bool(e.get('anchored')), 'plane': e.get('plane', 'osm'), 'plane_offset_m': e.get('plane_offset_m', 0.0),
        'balconies': bal, 'relief': relief_of(key, L),
    })
    zs = sorted(s['z'] for s in rows)
    spacing = float(np.median(np.diff(zs))) if len(zs) > 1 else 3.0
    spacing = min(max(spacing, 2.6), 4.2)
    upper = int(round((zs[-1] - zs[0]) / spacing)) + 1
    levels = upper + (1 if zs[0] > spacing * 0.9 else 0)  # a ground floor without a window row (shops, entrance)
    prev = out['buildings'].get(e['way'], {}).get('levels_from_photo', 0)
    out['buildings'][e['way']] = {'levels_from_photo': max(prev, levels), 'osm_levels': e['osm_levels']}
    kept += 1
    print(f"{key}: storeys {len(storeys)} x {len(columns)} windows (columns seen per storey {[s['columns_seen'] for s in storeys]}), shop={e['shopfront']}, levels_photo={levels} osm={e['osm_levels']}")
json.dump(out, open(OUT + (sys.argv[2] if len(sys.argv) > 2 else 'evidence_fl0wers.json'), 'w'), indent=1, ensure_ascii=False)
print('kept facades', kept, 'of', len(ev))
