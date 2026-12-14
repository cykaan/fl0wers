# Devir: ofis-tanima

- Durum: geliştirildi, denetçi (Kimi) denetimi bekliyor
- Kaynak: feature/opencode-iki-ajanli-dongu dalındaki phase3-shopping-offices,
  phase3-verify-gate ve phase2-ottoman-house-fix işleri bu dala taşındı. İlk ikisi
  denetçi 503 verdiği için denetlenmeden işaretlenmişti; o işaretler geçersizdir.
- Tamamlanan:
  - Ofis etiketi (office=*, government hariç; building:office=yes) binanın kendisindeyse
    her yerde ofis.
  - Ticari bölgede 5-7 kat yalnızca büyük taban (500 m² ve üstü) ve 4+ büyük komşu varsa ofis;
    diğerleri altı dükkân üstü konut.
  - Bölge dışındaki her etiketsiz binayı "commercial" yapan genel kural kaldırıldı.
  - Osmanlı evi yanlış pozitifleri: otel/ofis kullanımı, modern mimari etiketi, 3 katı aşan
    veya 1950 sonrası yerleşim (WSF) olan binalar Osmanlı evi sayılmıyor (looks_modern).
  - İki yeni birim testi; üç etiketli ofis alanı test verisine eklendi; holdout.py'ye
    FL0WERS_KEEP_TAGS ve FL0WERS_TAG_TRUTH seçenekleri.
- Ölçüm: tools/style-eval/README.md "Offices (December 2026)".
- Kalan: Kimi denetimi.
- Son test sonucu: cargo fmt --check, clippy -D warnings, cargo test hepsi geçti.
- Sıradaki adım: scripts/oto_gelistir.sh --yeniden-denetle ofis-tanima main

## Denetçi notları (yalnızca otomasyon yazar)

<!-- denetci-notlari:basla -->
(henüz denetim yapılmadı)
<!-- denetci-notlari:bita -->
