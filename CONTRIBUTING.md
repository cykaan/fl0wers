# Contributing to Fl0wers

Contributions are welcome: fixes, new building style packs (see the style language in the
README), engine integrations, test areas from your own city, bug reports with a place name.

- **Licence:** Fl0wers is dual-licensed under MIT OR Apache-2.0 (see LICENSE-MIT and
  LICENSE-APACHE); users pick either.
  Contributions are accepted under the same terms, with no extra agreement: sign off each
  commit with `git commit -s` (the [Developer Certificate of Origin](https://developercertificate.org/)),
  which says you have the right to send the change under this licence. The copyright of your
  contribution stays with you.
  / Katkılar aynı lisansla kabul edilir; her commit'i `git commit -s` ile imzalamanız yeterli,
  ek sözleşme yok. Katkınızın telif hakkı sizde kalır.
- **Before sending code:** `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` should pass.
- **Data:** do not add data whose licence forbids commercial use to the default path; such data
  belongs behind an off-by-default option with a warning (see `--noncommercial`). Never commit
  access tokens or keys; CI checks every commit with `python3 scripts/check_secrets.py --history`
  (a key that was committed once stays in the history even after it is removed, so revoke it).
- **Third-party code:** say where it comes from and under which licence; it has to be
  compatible with MIT OR Apache-2.0 (permissive licences such as
  MIT, Apache-2.0, BSD, ISC, Zlib; no GPL/AGPL code in the default build).
- **Paths:** CI fails when a file contains a path from someone's own computer (a home or user
  folder); check with `python3 scripts/check_local_paths.py`. / Dosyalarda kişisel bilgisayar
  yolları olmamalı.
- **AI tools:** contributions made with AI help are welcome; the sender signs off the commits in their
  own name. / Yapay zekâ yardımıyla yapılan katkılar kabul edilir; commit'leri gönderen imzalar.
