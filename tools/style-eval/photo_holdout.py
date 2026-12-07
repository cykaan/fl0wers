# SPDX-License-Identifier: AGPL-3.0-or-later
"""Phase 5 on modern Turkey: can the photo tell a building's kind where the map gives one?

usage: photo_holdout.py <fl0wers> <area.osm>=<crops_dir> ...

Answer key: buildings whose type the map gives (as in holdout.py) and that have a photo crop.
Compares, on those buildings: the map-only style choice with the type erased (holdout.py's
setting), CLIP on the photo alone, and the photo where it is sure, else the map rules.
Prompts written once, before the first run.
"""
import sys, os, json, subprocess, tempfile, collections
import xml.etree.ElementTree as ET
import torch, open_clip
from PIL import Image
from holdout import CLASS, OK, ERASE

PROMPTS = {
    'industrial': ['a photo of a factory or workshop building', 'a photo of an industrial warehouse with metal walls and roller doors'],
    'apartment': ['a photo of a residential apartment block with balconies', 'a photo of a multi-storey housing block'],
    'office': ['a photo of a glass office tower', 'a photo of a modern office building'],
    'commercial': ['a photo of a shopping mall', 'a photo of a store or supermarket building'],
    'house': ['a photo of a small detached house', 'a photo of a small one-storey house'],
    'public': ['a photo of a school building', 'a photo of a hospital or government building'],
}
TO_STYLE = {'industrial': 'industrial', 'apartment': 'apartment', 'office': 'office',
            'commercial': 'commercial', 'house': 'house', 'public': 'public'}
SURE = 0.6
MAP_UNSURE = 0.6  # the photo may overrule only map choices this unsure or less


def main():
    fl = sys.argv[1]
    model, _, prep = open_clip.create_model_and_transforms('ViT-B-32-quickgelu', pretrained='openai')
    tok = open_clip.get_tokenizer('ViT-B-32-quickgelu'); model.eval()
    classes = list(PROMPTS)
    with torch.no_grad():
        t = model.encode_text(tok([p for c in classes for p in PROMPTS[c]])); t = t / t.norm(dim=-1, keepdim=True)
        owner = [c for c in classes for _ in PROMPTS[c]]
        T = torch.stack([t[[i for i, o in enumerate(owner) if o == c]].mean(0) for c in classes]); T = T / T.norm(dim=-1, keepdim=True)
    tmp = tempfile.mkdtemp()
    n = r_ok = p_ok = c_ok = g_ok = 0
    conf = collections.Counter()
    for arg in sys.argv[2:]:
        osm, crops = arg.split('=')
        tree = ET.parse(osm); truth = {}
        for w in tree.getroot().iter('way'):
            tags = {x.get('k'): x for x in w.findall('tag')}
            b = tags.get('building')
            if b is None or b.get('v') not in CLASS:
                continue
            truth[w.get('id')] = CLASS[b.get('v')]
            b.set('v', 'yes')
            for k, x in tags.items():
                if k.startswith(ERASE):
                    w.remove(x)
        p = os.path.join(tmp, 'a.osm'); tree.write(p, encoding='utf-8')
        rep = os.path.join(tmp, 'a.json')
        subprocess.run([fl, 'build', p, '-o', os.path.join(tmp, 'a.glb'), '--styles-report', rep], check=True, capture_output=True)
        _rep = {str(x['way']): x for x in json.load(open(rep))['buildings']}
        rules = {w: x['style'] for w, x in _rep.items()}
        rconf = {w: x['confidence'] for w, x in _rep.items()}
        for way, cls in truth.items():
            f = os.path.join(crops, 'crops', way + '.jpg')
            if not os.path.exists(f):
                continue
            with torch.no_grad():
                e = model.encode_image(prep(Image.open(f).convert('RGB'))[None]); e = e / e.norm(dim=-1, keepdim=True)
                prob = (100.0 * e @ T.T).softmax(-1)[0]
            k = int(prob.argmax()); photo, pp = classes[k], float(prob[k])
            rule = rules.get(way, '(none)')
            rr = rule in OK[cls]; pr = TO_STYLE[photo] in OK[cls]
            gated = pp >= SURE and rconf.get(way, 0) <= MAP_UNSURE
            n += 1; r_ok += rr; p_ok += pr; c_ok += pr if pp >= SURE else rr; g_ok += pr if gated else rr
            conf[(cls, photo)] += 1
            print(os.path.basename(osm)[:12], way, cls, rule, photo, round(pp, 2))
    print(f'\nbuildings with a type and a photo: {n}')
    print(f'map rules (type erased) {r_ok}/{n} = {100 * r_ok / max(n, 1):.0f}%')
    print(f'photo alone             {p_ok}/{n} = {100 * p_ok / max(n, 1):.0f}%')
    print(f'photo if sure, else map {c_ok}/{n} = {100 * c_ok / max(n, 1):.0f}%')
    print(f'photo if sure and the map unsure (<= {MAP_UNSURE}), else map {g_ok}/{n} = {100 * g_ok / max(n, 1):.0f}%')
    print('truth -> photo:', dict(conf))


if __name__ == '__main__':
    main()
