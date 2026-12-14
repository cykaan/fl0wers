# SPDX-License-Identifier: MIT OR Apache-2.0
"""Phase 5 test: tell a building's style from a street photo with a zero-shot image model.

usage: photo_style.py <labels.json> <rules_report_dir> <area>=<crops_dir>[,<crops_dir>...] ...
                      [--write <dir>]

--write <dir> writes <dir>/<area>.photo-styles.json ({"<way id>": "<style id>"}) for every
building with a photo where the photo is sure; `fl0wers build --style-file` reads it. Places of
worship (the map's rules chose mosque or church) are left to the map.

For every hand-labelled building that has a photo crop (made by label_persp.py /
label_sheets.py, which save clean crops as crops/<way id>.jpg), CLIP (ViT-B/32, OpenAI
weights, via open_clip) compares the crop with a fixed set of text descriptions per style.
Several crops of one building are averaged. Prints, on the buildings with a photo: the rules'
accuracy (from `fl0wers build --styles-report`, <rules_report_dir>/<area>.json), the photo's,
and both combined (the photo decides when it is sure, else the rules).
The prompts were written once, before the first run, and are not tuned on these labels.
"""
import sys, os, json, collections
import torch, open_clip
from PIL import Image

PROMPTS = {
    'ottoman_house': [
        'a photo of a traditional Ottoman wooden house',
        'a photo of an old timber-framed house with a projecting upper floor and a tiled roof',
        'a photo of a historic two-storey wooden house in Turkey',
    ],
    'modern': [
        'a photo of a modern concrete apartment building',
        'a photo of a contemporary multi-storey building with flat facades',
        'a photo of a modern hotel or office building',
    ],
    'mosque': [
        'a photo of a mosque with a dome and minaret',
        'a photo of an Ottoman mosque',
    ],
    'kulliye': [
        'a photo of an Ottoman stone building with arches and small domes',
        'a photo of a historic stone madrasa or bath house',
    ],
}
RULES_OK = {'ottoman_house': {'ottoman_house'}, 'kulliye': {'kulliye'}, 'mosque': {'mosque'},
            'modern': {'apartment', 'shop_apartment', 'generic', 'house', 'modern_tr', 'commercial',
                       'office', 'toki_block'}}
SURE = 0.6
MAP_UNSURE = 0.6  # the photo may overrule only map choices this unsure or less  # photo probability needed to overrule the map rules
TO_STYLE = {'ottoman_house': 'ottoman_house', 'modern': 'generic', 'mosque': 'mosque', 'kulliye': 'kulliye'}
WORSHIP = {'mosque', 'church'}


def main():
    args = sys.argv[1:]
    out_dir = None
    if '--write' in args:
        i = args.index('--write'); out_dir = args[i + 1]; del args[i:i + 2]
    lab = json.load(open(args[0]))['areas']
    rep_dir = args[1]
    model, _, prep = open_clip.create_model_and_transforms('ViT-B-32-quickgelu', pretrained='openai')
    tok = open_clip.get_tokenizer('ViT-B-32-quickgelu')
    model.eval()
    classes = list(PROMPTS)
    with torch.no_grad():
        t = model.encode_text(tok([p for c in classes for p in PROMPTS[c]]))
        t = t / t.norm(dim=-1, keepdim=True)
        owner = [c for c in classes for _ in PROMPTS[c]]
        T = torch.stack([t[[i for i, o in enumerate(owner) if o == c]].mean(0) for c in classes])
        T = T / T.norm(dim=-1, keepdim=True)
    n = r_ok = p_ok = c_ok = s_ok = g_ok = 0
    conf = collections.Counter()
    rows = []
    for arg in args[2:]:
        written = {}
        area, dirs = arg.split('=')
        _rep = {str(x['way']): x for x in json.load(open(os.path.join(rep_dir, area + '.json')))['buildings']}
        rules = {w: x['style'] for w, x in _rep.items()}
        rconf = {w: x['confidence'] for w, x in _rep.items()}
        for way, truth in lab[area].items():
            if way == '530248239':
                continue  # conflicting labels, left out as in score.py
            files = [os.path.join(d, 'crops', way + '.jpg') for d in dirs.split(',')]
            files = [f for f in files if os.path.exists(f)]
            if not files:
                continue
            with torch.no_grad():
                ims = torch.stack([prep(Image.open(f).convert('RGB')) for f in files])
                e = model.encode_image(ims)
                e = e / e.norm(dim=-1, keepdim=True)
                prob = (100.0 * e @ T.T).softmax(-1).mean(0)
            k = int(prob.argmax())
            photo, pp = classes[k], float(prob[k])
            rule = rules.get(way, '(none)')
            rule_right = rule in RULES_OK[truth]
            comb_right = (photo == truth) if pp >= SURE else rule_right
            # as written to Fl0wers: places of worship stay with the map
            use = pp >= SURE and rule not in WORSHIP
            gated = use and rconf.get(way, 0) <= MAP_UNSURE
            g_ok += (photo == truth) if gated else rule_right
            safe_right = (photo == truth) if use else rule_right
            if gated:
                written[way] = TO_STYLE[photo]
            n += 1; r_ok += rule_right; p_ok += photo == truth; c_ok += comb_right; s_ok += safe_right
            conf[(truth, photo)] += 1
            rows.append((area, way, truth, rule, photo, round(pp, 2)))
        if out_dir:
            os.makedirs(out_dir, exist_ok=True)
            json.dump(written, open(os.path.join(out_dir, area + '.photo-styles.json'), 'w'), indent=1)
    for r in rows:
        print(*r)
    print(f'\nbuildings with a photo: {n}')
    print(f'map rules       {r_ok}/{n} = {100 * r_ok / n:.0f}%')
    print(f'photo alone     {p_ok}/{n} = {100 * p_ok / n:.0f}%')
    print(f'photo if sure (p >= {SURE}), else rules  {c_ok}/{n} = {100 * c_ok / n:.0f}%')
    print(f'same, places of worship left to the map  {s_ok}/{n} = {100 * s_ok / n:.0f}%')
    print(f'same, and only where the map is unsure (<= {MAP_UNSURE})  {g_ok}/{n} = {100 * g_ok / n:.0f}%  (written)')
    print('truth -> photo:', dict(conf))


if __name__ == '__main__':
    main()
