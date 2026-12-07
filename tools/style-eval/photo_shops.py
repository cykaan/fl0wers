# SPDX-License-Identifier: AGPL-3.0-or-later
"""What does a shop sell? Read it from the street photo of its front.

usage: photo_shops.py <fl0wers> <area.osm> <crops_dir> <out.json> [--sure 0.6]

Builds the area once to find the shops (buildings drawn as shop_apartment or commercial),
then shows each shop's photo crop (made by label_persp.py / label_sheets.py, crops/<way>.jpg)
to CLIP with one description per trade. Where the photo is sure, the trade is written to
out.json as {"<way id>": "<trade>"} for `fl0wers build --interiors --shop-file out.json`
(MCP: shop_file_path). Fl0wers uses it only where the map does not say what the shop sells;
the rest get a trade chosen by Fl0wers.

Tried on the Levent, Kızılay and OSTİM test photos (Dec 2026): of 21 shops with a photo,
night shots were useless, and in daylight a public office and a hotel came out as "bank"
(an office counter - close enough) but a plain street view came out as a phone shop. Treat
it as a hint for daylight photos taken straight at a shop front.
"""
import sys, os, json, subprocess, tempfile
import torch, open_clip
from PIL import Image

TRADES = {
    'bakery': 'a bakery shop front with bread and pastries',
    'convenience': 'a small grocery store or corner shop front',
    'supermarket': 'a supermarket entrance',
    'cafe': 'a cafe with tables and coffee',
    'restaurant': 'a restaurant or kebab shop front',
    'butcher': 'a butcher shop with meat',
    'pharmacy': 'a pharmacy shop front with a green cross',
    'clothes': 'a clothing store window with clothes on display',
    'shoes': 'a shoe store window',
    'hardware': 'a hardware store with tools',
    'hairdresser': 'a barber shop or hair salon',
    'mobile_phone': 'a mobile phone or electronics shop',
    'bank': 'a bank branch entrance',
    'jewelry': 'a jewellery store window',
}


def main():
    a = sys.argv[1:]
    fl, osm, crops, out = a[:4]
    sure = float(a[a.index('--sure') + 1]) if '--sure' in a else 0.6
    tmp = tempfile.mkdtemp()
    rep = os.path.join(tmp, 'r.json')
    subprocess.run([fl, 'build', osm, '-o', os.path.join(tmp, 'x.glb'), '--styles-report', rep], check=True, capture_output=True)
    shops = [str(x['way']) for x in json.load(open(rep))['buildings'] if x['style'] in ('shop_apartment', 'commercial')]
    model, _, prep = open_clip.create_model_and_transforms('ViT-B-32-quickgelu', pretrained='openai')
    tok = open_clip.get_tokenizer('ViT-B-32-quickgelu'); model.eval()
    names = list(TRADES)
    with torch.no_grad():
        T = model.encode_text(tok(['a photo of ' + TRADES[k] for k in names])); T = T / T.norm(dim=-1, keepdim=True)
    res, seen = {}, 0
    for way in shops:
        f = os.path.join(crops, 'crops', way + '.jpg')
        if not os.path.exists(f):
            continue
        im = Image.open(f).convert('RGB')
        if sum(im.convert('L').resize((32, 32)).getdata()) / 1024 < 70:
            print(way, '(night photo, skipped)')
            continue  # night shots: the model reads shop signs' glow as anything
        seen += 1
        with torch.no_grad():
            e = model.encode_image(prep(im)[None]); e = e / e.norm(dim=-1, keepdim=True)
            p = (100.0 * e @ T.T).softmax(-1)[0]
        k = int(p.argmax())
        print(way, names[k], round(float(p[k]), 2))
        if float(p[k]) >= sure:
            res[way] = names[k]
    json.dump(res, open(out, 'w'), indent=1)
    print(f'{len(shops)} shops, {seen} with a photo, {len(res)} read with confidence -> {out}')


if __name__ == '__main__':
    main()
