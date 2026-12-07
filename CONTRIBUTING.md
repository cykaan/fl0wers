# Contributing to Fl0wers

Contributions are welcome: fixes, new building style packs (see the style language in the
README), engine integrations, test areas from your own city, bug reports with a place name.

- **Licence:** Fl0wers is licensed under the GNU Affero General Public License v3.0 or later
  (see LICENSE). Every pull request needs agreement to the [CLA](CLA.md) (a tick in the pull
  request is enough). Why: the CLA keeps the project open under the AGPL and lets it also be
  offered under a commercial licence when needed; the copyright of your contribution stays
  with you. / CLA, projenin AGPL altında açık kalmasını ve gerektiğinde ticari lisansla da
  sunulabilmesini sağlar; katkınızın telif hakkı sizde kalır.
- **Before sending code:** `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` should pass.
- **Data:** do not add data whose licence forbids commercial use to the default path; such data
  belongs behind an off-by-default option with a warning (see `--noncommercial`). Never commit
  access tokens or keys.
- **Third-party code:** say where it comes from and under which licence; it has to be
  compatible with the AGPL-3.0.
- **Paths:** CI fails when a file contains a path from someone's own computer (a home or user
  folder); check with `python3 scripts/check_local_paths.py`. / Dosyalarda kişisel bilgisayar
  yolları olmamalı.
- **AI tools:** contributions made with AI help are welcome; you sign the CLA for them in your
  own name. / Yapay zekâ yardımıyla yapılan katkılar kabul edilir; CLA'yı gönderen imzalar.
