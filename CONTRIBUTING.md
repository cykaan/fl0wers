# Contributing to Fl0wers

Contributions are very welcome! The most wanted ones:

- **Building styles from your region.** Your city's houses, blocks and landmarks as a style pack.
- **Test places.** A place where Fl0wers draws something wrong, with its name.
- **Props.** A fountain, statue or kiosk that deserves its own model.
- **Engine integrations and fixes.**

Fl0wers is complete from its maintainer's side (v0.11.2): the open work in
[`ROADMAP.md`](ROADMAP.md) (Phases 3 and 5) is yours to take on. Issues and pull requests can be written in
English or Turkish. / *Türkçe de yazabilirsiniz.*

## Build & Test

```bash
cargo fmt --all                                        # format
cargo clippy --workspace --all-targets -- -D warnings  # lint
cargo test --workspace --release                       # unit and integration tests
cargo run --release -p fl0wers-cli -- build examples/ornek_mahalle.osm --height-grid off -o mahalle.glb -p mahalle.png
python3 scripts/check_local_paths.py                   # no paths from your own computer
python3 scripts/check_secrets.py                       # no keys or tokens
```

CI runs all of these, builds the example levels for Unreal and checks them with
`tools/engine-test/check_unreal.py`, and scans every commit for secrets.

## Repo Layout

- `crates/fl0wers-core`: OSM reader, buildings, roofs, facades, interiors, styles, props, terrain,
  `.glb` writer and the preview renderer
- `crates/fl0wers-core/styles`: built-in building styles, one JSON pack each
- `crates/fl0wers-core/engines`: the scripts written into Unreal, Godot and Unity projects (MIT)
- `crates/fl0wers-cli` / `fl0wers-mcp`: the `fl0wers` command and the MCP server for agents
- `props/`: the prop library (`.sculta` scripts for [Sculta-TR](https://github.com/cykaan/sculta-tr),
  ready-made `.glb` files, `props.toml`)
- `tools/`: elevation grids, height data, the street-photo pipeline, style evaluation, engine tests
- `examples/`: small map extracts the tests and CI build
- `docs/`: the [full guide](docs/GUIDE.md) and its pictures

## Five Rules to Keep in Mind

1. **Same input, same bytes.** A level depends only on its inputs and seed. No clocks, no random
   seeds from the system, no order that changes between runs.
2. **Never draw what you can't back up.** When the map says too little, draw the building plain
   rather than inventing balconies or shop fronts. Every style choice comes with a reason in
   `--styles-report`.
3. **Commercial use stays free.** Data whose licence forbids commercial use (CC BY-NC and the like)
   never goes on the default path: it belongs behind `--noncommercial`, off by default, with a
   warning. Credits for every data source go into the level.
4. **No code linking to Sculta-TR.** Fl0wers runs Sculta-TR as a separate program and only reads the
   `.glb` files it writes. Sculta-TR is GPL; Fl0wers stays MIT OR Apache-2.0.
5. **Small and headless.** No GPU, no editor, no network unless the user asked for a download.
   If your change makes the binary noticeably bigger or a build noticeably slower, say so in the PR
   with the numbers.

## Sending Changes

- **Bug fix or small improvement?** Just open a PR with a test, or an example place that shows it.
- **New style pack?** Add the JSON, a picture of it on a real place, and the place name.
- **Big new feature, option or data source?** Open an issue first so we agree on the shape before
  you spend time building it.
- **Sign off every commit** with `git commit -s` (the
  [Developer Certificate of Origin](https://developercertificate.org/)): it says you have the
  right to send the change under the project's licence. No other agreement is needed, and the
  copyright of your contribution stays with you.
- **AI-assisted work is welcome.** You sign off the commits in your own name, so read what you
  send.
- **Never commit access tokens or keys.** A key committed once stays in the history even after it
  is removed, so revoke it. Keep the Mapillary token outside the repository.
- **Third-party code:** say where it comes from and under which licence. It must be permissive
  (MIT, Apache-2.0, BSD, ISC, Zlib and the like); no GPL or AGPL code in the default build.

## License

MIT OR Apache-2.0 ([`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE)).
Contributions are licensed the same way. The Fl0wers name and logo are not licensed with the code
([`TRADEMARKS.md`](TRADEMARKS.md)).
