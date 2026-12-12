#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Bir görev dalını Kimi (NVIDIA API) ile salt-okunur denetler.

GitHub Actions'ta çalışır; bilgisayarda veya Codespace'te komut gerekmez.
Denetçiye yalnızca `git diff <temel>...HEAD` gönderilir; denetçi hiçbir dosyayı
değiştiremez. Sonuç yalnızca denetçinin son satırından okunur:

  çıkış 0  -> TEMIZ
  çıkış 1  -> DUZELT
  çıkış 75 -> DENETLENEMEDİ (anahtar yok, API meşgul veya cevap anlaşılmadı)

Anahtar yalnızca NVIDIA_API_KEY ortam değişkeninden okunur; hiçbir yere yazılmaz.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

API_URL = os.environ.get("KIMI_API_URL", "https://integrate.api.nvidia.com/v1/chat/completions")
MODEL = "moonshotai/kimi-k3.1-pro"
BEKLEMELER = tuple(int(x) for x in os.environ.get("KIMI_BEKLEMELER", "15 60 180").split())
MAX_DIFF = 180_000
DENETLENEMEDI = 75

# Sıkıştırılmış veri denetçiye gönderilmez. Denetim altyapısı (iş akışı ve bu betik) ancak
# kurulum dalındakiyle birebir aynıysa farktan çıkarılır (--haric); değiştirilmişse denetçi görür.
HARIC = (":(exclude)*.gz",)

SISTEM = """Sen Fl0wers deposunun salt-okunur kod denetçisisin. Sana bir görev dalının
ana dala göre farkı (git diff) verilecek. Yalnızca bu farkı incele.

Bulguları önem derecesine göre (KRİTİK / ÖNEMLİ / KÜÇÜK), dosya ve satır
referanslarıyla, Türkçe yaz. Özellikle bak:
- doğruluk hataları, kenar durumlar, testlerin gerçekten iddia edileni sınaması;
- ölçüm iddialarının (README/rapor) kodla tutarlılığı, test verisine aşırı uyum;
- sır, token veya kişisel bilgisayar yolu sızıntısı;
- lisans: SPDX başlıkları ve LICENSE dosyasına dokunulmamış olmalı.

Düzeltilmesi gereken bir sorun varsa çıktının son satırına tam olarak DUZELT yaz;
sorun yoksa çıktının son satırına tam olarak TEMIZ yaz. Son satırda başka bir şey olmasın."""


def git(*args: str) -> str:
    return subprocess.run(
        ["git", *args], check=True, capture_output=True, text=True
    ).stdout


def son_satir(metin: str) -> str:
    satirlar = [s.strip().strip("`*").strip() for s in metin.strip().splitlines() if s.strip()]
    return satirlar[-1] if satirlar else ""


def maskele(metin: str, anahtar: str) -> str:
    if anahtar:
        metin = metin.replace(anahtar, "[REDACTED]")
    return re.sub(r"nvapi-[A-Za-z0-9_-]{8,}", "[REDACTED]", metin)


def kimi(anahtar: str, kullanici: str) -> tuple[str, str]:
    """Denetçiyi çağırır; geçici hatalarda artan beklemeyle yeniden dener."""
    govde = json.dumps(
        {
            "model": MODEL,
            "messages": [
                {"role": "system", "content": SISTEM},
                {"role": "user", "content": kullanici},
            ],
            "temperature": 0.2,
            "max_tokens": int(os.environ.get("KIMI_MAX_TOKENS", "32768")),
        }
    ).encode("utf-8")
    son_hata = ""
    for deneme in range(len(BEKLEMELER) + 1):
        istek = urllib.request.Request(
            API_URL,
            data=govde,
            headers={
                "Authorization": f"Bearer {anahtar}",
                "Content-Type": "application/json",
                "Accept": "application/json",
            },
        )
        try:
            with urllib.request.urlopen(istek, timeout=900) as cevap:
                veri = json.load(cevap)
            secim = veri["choices"][0]
            mesaj = secim.get("message") or {}
            bilgi = (
                f"bitiş nedeni: {secim.get('finish_reason')}, "
                f"kullanım: {json.dumps(veri.get('usage') or {}, ensure_ascii=False)}, "
                f"düşünme metni: {len(mesaj.get('reasoning_content') or '')} karakter"
            )
            return (mesaj.get("content") or ""), bilgi
        except urllib.error.HTTPError as hata:
            son_hata = f"HTTP {hata.code}"
            if hata.code != 429 and hata.code < 500:
                raise RuntimeError(f"denetçi isteği reddedildi ({son_hata})") from None
        except (urllib.error.URLError, TimeoutError, OSError) as hata:
            son_hata = type(hata).__name__
        if deneme < len(BEKLEMELER):
            print(f"Denetçi geçici hata ({son_hata}); {BEKLEMELER[deneme]} sn sonra yeniden.", file=sys.stderr)
            time.sleep(BEKLEMELER[deneme])
    raise TimeoutError(f"denetçiye ulaşılamadı ({son_hata})")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--temel", default="origin/main")
    parser.add_argument("--cikti", type=pathlib.Path, required=True)
    parser.add_argument("--haric", action="append", default=[], help="farktan çıkarılacak yol")
    args = parser.parse_args()

    anahtar = os.environ.get("NVIDIA_API_KEY", "").strip()
    dal = git("rev-parse", "--abbrev-ref", "HEAD").strip()
    bas = git("rev-parse", "HEAD").strip()
    taban = git("merge-base", args.temel, "HEAD").strip()
    haric = list(HARIC) + [f":(exclude){yol}" for yol in args.haric]
    diff = git("diff", "--no-ext-diff", f"{taban}..HEAD", "--", ".", *haric)
    log = git("log", "--oneline", f"{taban}..HEAD")
    kesik = len(diff) > MAX_DIFF
    if kesik:
        diff = diff[:MAX_DIFF] + "\n[... fark kısaltıldı ...]\n"

    def yaz(sonuc: str, govde: str) -> None:
        args.cikti.write_text(
            f"# Kimi denetimi: {sonuc}\n\n- Dal: `{dal}`\n- Commit: `{bas[:7]}`\n"
            f"- Temel: `{taban[:7]}`\n- Model: `{MODEL}`\n\n{maskele(govde, anahtar)}\n",
            encoding="utf-8",
        )

    if not diff.strip():
        yaz("DENETLENEMEDİ", "Ana dala göre denetlenecek fark yok.")
        return DENETLENEMEDI
    if not anahtar:
        yaz("DENETLENEMEDİ", "NVIDIA_API_KEY sırrı tanımlı değil; denetim yapılmadı.")
        return DENETLENEMEDI

    istek = (
        f"Dal: {dal}\nCommitler:\n{log}\n"
        + ("Not: fark çok uzun olduğu için kısaltıldı.\n" if kesik else "")
        + f"\nFARK:\n{diff}"
    )
    try:
        cevap, bilgi = kimi(anahtar, istek)
    except (TimeoutError, RuntimeError, KeyError, ValueError) as hata:
        yaz("DENETLENEMEDİ", f"Denetçi çalıştırılamadı: {hata}")
        return DENETLENEMEDI

    karar = son_satir(cevap)
    if karar == "TEMIZ":
        yaz("TEMIZ", f"{cevap}\n\n_{bilgi}_")
        return 0
    if karar == "DUZELT":
        yaz("DUZELT", f"{cevap}\n\n_{bilgi}_")
        return 1
    yaz(
        "DENETLENEMEDİ",
        f"Denetçi cevabının son satırı TEMIZ veya DUZELT değil ({bilgi}).\n\n" + (cevap or "(boş cevap)"),
    )
    return DENETLENEMEDI


if __name__ == "__main__":
    raise SystemExit(main())
