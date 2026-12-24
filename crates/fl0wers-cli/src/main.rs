// SPDX-License-Identifier: MIT OR Apache-2.0
//! `fl0wers` command-line tool.

#[path = "../../fl0wers-mcp/src/chmfetch.rs"]
#[allow(dead_code)]
mod chmfetch;
#[path = "../../fl0wers-mcp/src/dem.rs"]
#[allow(dead_code)]
mod dem;
#[path = "../../fl0wers-mcp/src/gemfetch.rs"]
#[allow(dead_code)]
mod gemfetch;
#[path = "../../fl0wers-mcp/src/msfetch.rs"]
#[allow(dead_code)]
mod msfetch;
#[path = "../../fl0wers-mcp/src/osmfetch.rs"]
#[allow(dead_code)]
mod osmfetch;
#[path = "../../fl0wers-mcp/src/wdfetch.rs"]
#[allow(dead_code)]
mod wdfetch;
#[path = "../../fl0wers-mcp/src/wsffetch.rs"]
#[allow(dead_code)]
mod wsffetch;
use fl0wers_core::{build_from_osm, glb, render, BuildOptions};
use std::process::ExitCode;
use std::time::Instant;

const HELP: &str = "fl0wers - build game-level geometry from OpenStreetMap data

USAGE:
  fl0wers locate <place name>   print the place's lat,lon
  fl0wers props [--props-dir <dir>] [--sculta-tr <path>] [--rebuild]
                             list the prop library; --rebuild remakes the ready-made .glb
                             files of a library folder with Sculta-TR
  fl0wers build <input.osm> [options]
  fl0wers build --place <name> | --at <lat,lon>  [--radius <m>] [options]
                             download the map for a place (OpenStreetMap) instead of a file

OPTIONS:
  -o, --out <file.glb>        write the scene as binary glTF
  -p, --preview <file.png>    write a preview image
      --view <iso|top|iso:N>  preview camera; iso:N looks from compass bearing N (default: iso)
      --size <px>             preview size in pixels (default: 1024)
      --focus <lat,lon,r>     preview only the area within r metres of a point
      --default-levels <n>    storeys when OSM gives no height (default: 3)
      --level-height <m>      metres per storey (default: 3.0)
      --tree-height <m>       default tree height (default: 7.0)
      --no-roof-guess         keep roofs flat when OSM has no roof:shape
      --no-facades            skip windows, doors, shop fronts, balconies and roof things
                              (solar heaters, tanks, antennas)
      --no-lane-markings      no lines painted on roads (main roads are otherwise painted by
                              their class even when the map gives no lanes)
      --drop-flat-normals     leave the normals out of the .glb where they are exactly the
                              flat ones each triangle's winding gives (walls, windows, roads,
                              roofs): about a quarter smaller, viewers compute them as glTF
                              asks; smooth parts (tree crowns, domes) keep theirs
      --whole-file            keep everything in the .osm file, even past its <bounds>
                              (by default a file with bounds is cut to them); stray points
                              far from the rest of the map are still left out, with a warning
      --no-guessed-styles     draw plain what the map says nothing about, rather than
                              guessing from footprint and neighbours
      --no-guessed-crossing-signs
                              no St Andrew's cross on railway crossings the map gives no
                              barriers or signs for (otherwise put up, as in Turkey)
      --no-guessed-airfield-markings
                              plain runways, taxiways and helipads (otherwise they get the
                              standard paint: centre lines, edges, thresholds, the H)
      --no-guessed-speed-signs
                              no speed limit signs (otherwise put up where a road's signed
                              limit differs from the road traffic comes from)
      --no-guessed-fuel-stations
                              no pumps or canopies at fuel stations (otherwise a row of pump
                              islands, under the mapped canopy or a guessed one beside the road)
      --no-guessed-substations
                              no fence or transformers in substation yards (otherwise a fence
                              round the yard and transformers inside, where none are mapped)
      --no-guessed-switch-machines
                              no point machines or levers at railway switches (otherwise one
                              beside each plain turnout, a lever where it is worked by hand)
      --flat-water           keep water at street level (without terrain it otherwise lies
                             0.9 m lower, between quays and banks)
      --no-guessed-minarets   leave the slim round parts of a mosque that say nothing of
                              themselves as plain towers (otherwise they are minarets),
                              and give great mosques mapped with no minaret none
      --no-guessed-paving     leave paved squares without bands of another stone,
                              and the ground between close town buildings bare
      --no-guessed-big-roofs  leave the large flat roofs of malls, works and warehouses
                              without ventilation units and skylights
      --no-guessed-house-details
                              leave houses without chimneys and garage doors
      --no-guessed-gardens    leave the ground round detached houses without lawns,
                              driveways, hedges, fences, trees and bushes
      --no-guessed-mosques    leave great Turkish mosques mapped as an outline a plain
                              block (otherwise: arcaded court, stepped hall, half domes;
                              rows of domes on the oldest)
      --no-guessed-park-trees  no trees in parks the map has none of
      --no-guessed-stalls     leave open-air markets empty
      --no-guessed-tables     one set of tables for each cafe with seating outside, not rows of them
      --no-guessed-shop-fronts  no fronts with sign and awning for the shops mapped as points
      --no-guessed-dormers    leave out the dormers on the pitched roofs of town buildings
      --no-row-roofs          keep the ridge along the longer side in houses built wall to wall
      --no-nearby-roofs       guess roofs by the country alone, not by those mapped nearby
      --no-nearby-storeys     do not fit heights measured from above, or the default height, to
                              the storeys the map gives the buildings nearby
      --no-known-landmarks    draw famous buildings (Burj Al Arab, Sydney Opera House, Taj Mahal,
                              Galata Tower, ...) as the map has them, not in their own shape
      --no-known-leans        stand towers known to lean (Pisa's) upright
      --no-closed-gaps        leave a building part that hangs in the air over the building
                              below it there (otherwise it is let down onto that)
      --no-sidewalks          no raised sidewalks along streets (otherwise drawn where the map
                              says, and on street sides lined with buildings)
      --no-ground-cover       keep the open ground one colour (no grass, dry grass or rock
                              patches placed by the ground's shape)
      --facade-detail <full|low>  low = panes and balcony slabs only (default: full)
      --facade-evidence <file.json>  windows observed in street photos (replaces the rules on those walls)
      --style-pack <file.json>  add or replace building styles (repeatable; see styles/*.json)
      --styles-report <file.json>  write each building's style, confidence and reason
      --style <id>           draw every building (except places of worship) in this style
      --style-for <way>=<id> draw one building (OSM way id) in this style (repeatable)
      --style-file <file>    styles per building from a JSON file of way id -> style id
                             (e.g. from street photos: tools/style-eval/photo_style.py)
      --gameplay <file.json> write the gameplay layer: walkable grid, cover, loot and spawn points
      --interiors-near <lat,lon,r>  fit out only buildings within r metres of a point
      --save-osm <file.osm>  keep a copy of the downloaded map
      --origin <lat,lon[,h]> fixed 0,0 point (and ground height there, m above sea level) so
                             separately built levels line up
      --season <s>           summer (default), autumn (coloured leaves) or winter (bare)
      --ruin <kind>          age the place: aged (eskimiş), abandoned (terk edilmiş) or
                             apocalyptic (kıyamet sonrası): dirt, broken windows, ivy, cracked
                             roads, weeds, wrecked cars and dolmuş, rubble, collapsed blocks
      --ruin-level <0-1>     how far gone (default 1)   --ruin-seed <n>  another variation
      --chunk <m>            split the level into square cells of this size (separate nodes,
                             for streaming: Unreal World Partition and the like)
      --tile <i,j>           build square i,j (east, north) of a grid from --origin; squares
                             meet edge to edge (--tile-size, default 1000 m)
      --interiors-around <m> fit out only buildings within this many metres of the middle
      --shop-file <file>     what shops sell where the map does not say: way id -> shop value
                             (bakery, pharmacy, cafe...; e.g. tools/style-eval/photo_shops.py)
      --cutaway <m>          preview only: cut everything above this height away (to see rooms)
      --interiors            enterable ground floors: open doors, rooms with doorways (four-sided buildings)
      --unreal <dir>         Unreal Engine 5 package: level.glb, markers in UE centimetres and
                             an editor script that imports it with PlayerStarts, cover, loot,
                             rooms and a NavMesh volume (turns the gameplay layer on)
      --godot <dir>          the same for Godot 4 (GDScript editor script)
      --unity <dir>          the same for Unity (C# editor menu: Tools > Fl0wers)
      --gameplay-markers     also show those points as coloured posts in the level and preview
      --list-styles          list the available styles (built-in and --style-pack) and exit
      --heights <file.json>  building heights from another dataset where the map has none
                             (see tools/heights/README.md)
      --terrain <file.asc>   real ground heights (ESRI ASCII grid in lat/lon); a file
                             <file>.source.txt next to it, if present, is the data credit
      --recipe <file>        rebuild from the recipe stored in a Fl0wers .glb (or a .json
                             holding it); options given here override it
      --fresh                download the map again even if a copy from the last week is
                             cached (map downloads are kept for 7 days)
      --piap <dir>           also write a Persistent in a Pocket scene into <dir>: <id>.json,
                             <id>.bin, <id>_bina.bin, <id>_agac.bin (facades are left to the
                             game's kit unless --piap-facades); --piap-id <id> names it,
                             --piap-box s,w,n,e sets the area, --piap-ayar <ayar.json> reads
                             entry, walkable area, game buildings and colours from PIAP
                             settings, and war damage (fighting points, front lines,
                             barricades, protected buildings); --piap-no-damage leaves
                             every building intact
      --low-bridges          bridge decks at street level instead of 5 m and more above it,
                             for games that walk on one level (no ramps or stairs)
      --footprints auto|<file>
                             add the buildings the map lacks from satellite footprints:
                             auto = Microsoft Global ML Building Footprints (ODbL, cached),
                             or a GeoJSON-lines file (.gz allowed); the map's buildings win
      --height-grid auto|off building heights where the map has none from Google's GEM-15
                             (15 m surface minus terrain, CC BY 4.0, commercial use allowed;
                             only the tiles over the area are read, cached). On by default;
                             with no network the map's heights and guesses are used
      --canopy               add the trees the map lacks and give every tree its real height,
                             from Meta/WRI's 1 m canopy height map (a few MB per km², cached)
      --settled auto|<file.tif>
                             when each spot was first built up (DLR World Settlement Footprint
                             Evolution, 30 m, 1985-2015): a style hint for buildings the map
                             gives neither type nor height (new districts: blocks, TOKİ)
      --built-by <year>      leave out buildings first built up after that year (e.g. 2004),
                             by the same data; turns --settled auto on if it is not given
      --pcg <file.json>      also write the level as data for procedural tools (Unreal PCG and
                             the like): footprints, heights, styles, street fronts, road centre
                             lines with class and width, trees (engine packages get it too)
      --noncommercial        allow data that forbids commercial use (e.g. GlobalBuildingAtlas
                             heights, CC BY-NC); the level is marked non-commercial
      --quiet                no 'Made with Fl0wers' credit note after the build (or set
                             FL0WERS_NO_CREDIT=1)
      --keep-surface         keep the raw height data (by default the roofs and tree tops
                             that satellite heights include are removed under buildings/woods)
      --props on|off         props: fountains, statues, monuments, clock towers, sebils and
                             kiosks modelled with Sculta-TR, placed where the map has them
                             (default on; without Sculta-TR the ready-made models are used)
      --props-dir <dir>      your own prop library (props.toml + .sculta scripts), used
                             before the built-in one
      --sculta-tr <path>     Sculta-TR's `sculta` program (or its folder; old name --forma-tr) to make props in the
                             sizes the map gives (else FL0WERS_SCULTA_TR, else sculta on PATH)
      --heykel-ayari <file.json>  (--statues) statue settings: pose (ayakta, selam, oturan,
                             atli, grup, bust, yok), height, pedestal, steps and material per
                             statue, by OSM id, Wikidata id or name; wins over the map
      --heykel-wikidata      (--statues-wikidata) also read each statue's kind, height and
                             material from Wikidata (CC0; cached)
      --heykel-listesi <file.json>  (--statues-list) write the statues found and how each is
                             drawn, as a settings file to correct and pass back
      --json                  print the report as JSON
  -h, --help                  show this help
  -V, --version               show version
";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ERR: {e}");
            ExitCode::FAILURE
        }
    }
}

fn need<'a>(it: &mut impl Iterator<Item = &'a String>, flag: &str) -> Result<&'a String, String> {
    it.next().ok_or_else(|| format!("{flag} needs a value"))
}

/// `fl0wers openings <front-on facade photo> --ppm <pixels per metre> [--sens 0..1]
/// [--overlay out.png]`: windows, doors and shop fronts found by rule, as JSON.
fn openings_cmd(args: &[String]) -> Result<(), String> {
    let mut path = None;
    let (mut ppm, mut sens, mut overlay) = (40.0f64, 0.5f64, None::<&String>);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--ppm" => {
                ppm = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--ppm wants a number")?
            }
            "--sens" => {
                sens = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--sens wants 0..1")?
            }
            "--overlay" => overlay = it.next(),
            _ => path = Some(a),
        }
    }
    let path = path.ok_or("openings needs an image (jpg or png)")?;
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (rgb, w, h) = decode_rgb(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let f = fl0wers_core::openings::find(&rgb, w, h, ppm, sens.clamp(0.0, 1.0));
    println!("{}", serde_json::to_string_pretty(&f.to_json()).unwrap());
    if let Some(out) = overlay {
        let mut img = rgb.clone();
        let mut dot = |x: usize, y: usize, c: [u8; 3]| {
            if x < w && y < h {
                img[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&c);
            }
        };
        for o in &f.openings {
            let c = match o.kind {
                fl0wers_core::openings::Kind::Window => [0, 220, 255],
                fl0wers_core::openings::Kind::Door => [255, 60, 60],
                fl0wers_core::openings::Kind::Shop => [255, 200, 0],
            };
            let (x0, x1) = ((o.x0 * ppm) as usize, ((o.x1 * ppm) as usize).min(w - 1));
            let (y0, y1) = (
                h.saturating_sub((o.z1 * ppm) as usize),
                h.saturating_sub((o.z0 * ppm) as usize + 1),
            );
            for t in 0..2 {
                for x in x0..=x1 {
                    dot(x, y0 + t, c);
                    dot(x, y1.saturating_sub(t), c);
                }
                for y in y0..=y1 {
                    dot(x0 + t, y, c);
                    dot(x1.saturating_sub(t), y, c);
                }
            }
        }
        let file = std::fs::File::create(out).map_err(|e| format!("cannot write {out}: {e}"))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let _ = enc.add_text_chunk("Software".into(), fl0wers_core::render::SOFTWARE.into());
        enc.write_header()
            .and_then(|mut wr| wr.write_image_data(&img))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn decode_rgb(bytes: &[u8]) -> Result<(Vec<u8>, usize, usize), String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut r = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; r.output_buffer_size().ok_or("png too big")?];
        let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let (w, h) = (info.width as usize, info.height as usize);
        let ch = info.color_type.samples();
        let rgb: Vec<u8> = buf[..w * h * ch]
            .chunks(ch)
            .flat_map(|p| {
                if ch >= 3 {
                    [p[0], p[1], p[2]]
                } else {
                    [p[0], p[0], p[0]]
                }
            })
            .collect();
        return Ok((rgb, w, h));
    }
    let opts = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(bytes, opts);
    let rgb = dec.decode().map_err(|e| format!("{e:?}"))?;
    let (w, h) = dec.dimensions().ok_or("no size")?;
    Ok((rgb, w, h))
}

/// The one-line, polite request for a credit shown to people after a build (never in
/// --json output or MCP answers). Off with --quiet or FL0WERS_NO_CREDIT=1. Turkish when the
/// system (or FL0WERS_LANG) is Turkish, English otherwise.
fn credit_note() -> Option<&'static str> {
    if std::env::var("FL0WERS_NO_CREDIT").is_ok_and(|v| !v.is_empty() && v != "0") {
        return None;
    }
    let lang = std::env::var("FL0WERS_LANG")
        .ok()
        .or_else(sys_locale::get_locale)
        .unwrap_or_default()
        .to_ascii_lowercase();
    Some(if lang.starts_with("tr") {
        "Fl0wers ile yaptıysan 'Made with Fl0wers' yazarsan seviniriz 🙂"
    } else {
        "Made something with Fl0wers? A 'Made with Fl0wers' credit is appreciated."
    })
}

/// Flags that only say where to write or how to show the result: left out of the recipe.
const OUTPUT_FLAGS: &[(&str, bool)] = &[
    ("-o", true),
    ("--out", true),
    ("-p", true),
    ("--preview", true),
    ("--view", true),
    ("--size", true),
    ("--focus", true),
    ("--cutaway", true),
    ("--styles-report", true),
    ("--save-osm", true),
    ("--gameplay", true),
    ("--unreal", true),
    ("--godot", true),
    ("--unity", true),
    ("--recipe", true),
    ("--pcg", true),
    ("--json", false),
    ("--quiet", false),
    ("--list-styles", false),
    // machine-specific paths: never stored in a level
    ("--sculta-tr", true),
    ("--forma-tr", true), // old name of --sculta-tr
    ("--props-dir", true),
    ("--heykel-ayari", true),
    ("--statues", true),
    ("--heykel-listesi", true),
    ("--statues-list", true),
];

/// The build's recipe: the version and every option that shapes the level (not where the
/// files go). Stored in the .glb; `fl0wers build --recipe <file>` rebuilds from it.
fn recipe_of(args: &[String]) -> serde_json::Value {
    let mut keep = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if let Some((_, takes)) = OUTPUT_FLAGS.iter().find(|(f, _)| *f == args[i]) {
            i += if *takes { 2 } else { 1 };
            continue;
        }
        keep.push(args[i].clone());
        i += 1;
    }
    // the height grid's setting always goes in, so a recipe made before it was on by default
    // (none in its options) can be told apart and rebuilt as it was (see with_recipe)
    if !keep.iter().any(|a| a == "--height-grid") {
        keep.extend(["--height-grid".to_string(), "auto".to_string()]);
    }
    serde_json::json!({ "fl0wers": env!("CARGO_PKG_VERSION"), "args": keep })
}

/// `--recipe <file.glb|file.json>`: put the recipe's options first, so options given on the
/// command line (an output file, a different seed) still win.
fn with_recipe(args: Vec<String>) -> Result<Vec<String>, String> {
    let Some(i) = args.iter().position(|a| a == "--recipe") else {
        return Ok(args);
    };
    let path = args
        .get(i + 1)
        .ok_or("--recipe needs a .glb or .json file")?;
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let json: serde_json::Value = if bytes.starts_with(b"glTF") && bytes.len() > 20 {
        let n = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&bytes[20..(20 + n).min(bytes.len())])
            .map_err(|e| format!("{path}: bad glTF header: {e}"))?;
        doc["extras"]["recipe"].clone()
    } else {
        let v: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("{path}: not JSON: {e}"))?;
        if v.get("recipe").is_some() {
            v["recipe"].clone()
        } else {
            v
        }
    };
    let mut rec: Vec<String> = json["args"]
        .as_array()
        .ok_or(format!("{path}: no Fl0wers recipe inside"))?
        .iter()
        .filter_map(|a| a.as_str().map(String::from))
        .collect();
    // made when the height grid was off unless asked for: rebuild it that way
    if !rec.iter().any(|a| a == "--height-grid") {
        rec.extend(["--height-grid".to_string(), "off".to_string()]);
    }
    if let Some(v) = json["fl0wers"].as_str() {
        if v != env!("CARGO_PKG_VERSION") {
            eprintln!(
                "note: recipe made with fl0wers {v}, this is {}; the result may differ",
                env!("CARGO_PKG_VERSION")
            );
        }
    }
    let mut out = vec![args[0].clone()];
    out.extend(rec);
    out.extend(args[1..i].iter().cloned());
    out.extend(args[i + 2..].iter().cloned());
    Ok(out)
}

/// Turkish when the system (or FL0WERS_LANG) is Turkish.
fn turkish() -> bool {
    std::env::var("FL0WERS_LANG")
        .ok()
        .or_else(sys_locale::get_locale)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .starts_with("tr")
}

/// The prop library (a user's folder first, then the built-in one) and Sculta-TR, if found.
fn prop_setup(
    dir: Option<&str>,
    sculta_tr: Option<&str>,
) -> Result<fl0wers_core::props::Props, String> {
    use fl0wers_core::props::{Library, Props};
    let mut lib = Library::builtin();
    if let Some(d) = dir {
        lib = lib.after(Library::load_dir(std::path::Path::new(d)).map_err(|e| e.to_string())?);
    }
    let given = sculta_tr.map(std::path::Path::new);
    let props = Props::new(lib, given);
    if let (Some(f), None) = (sculta_tr, &props.sculta) {
        eprintln!("note: --sculta-tr {f}: no working sculta there; ready-made props are used");
    }
    Ok(props)
}

/// The summary line for props, if any were placed or skipped.
fn props_line(r: &fl0wers_core::props::Report) -> Option<String> {
    if r.placed.is_empty() && r.skipped.is_empty() {
        return None;
    }
    let tr = turkish();
    let mut out = format!(
        "props: {}",
        if r.placed.is_empty() {
            "-".to_string()
        } else {
            r.placed
                .iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    let mut how = Vec::new();
    if r.made > 0 {
        how.push(format!(
            "{} {}",
            r.made,
            if tr {
                "Sculta-TR ile üretildi"
            } else {
                "made with Sculta-TR"
            }
        ));
    }
    if r.cached > 0 {
        how.push(format!(
            "{} {}",
            r.cached,
            if tr { "önbellekten" } else { "from the cache" }
        ));
    }
    if r.ready > 0 {
        how.push(format!(
            "{} {}",
            r.ready,
            if tr { "hazır model" } else { "ready-made" }
        ));
    }
    if !how.is_empty() {
        out.push_str(&format!(" ({})", how.join(", ")));
    }
    if r.ready_instead > 0 {
        out.push_str(&if tr {
            format!(
                " | {} tanesi haritadaki ölçü yerine hazır ölçüde (sculta-tr yok)",
                r.ready_instead
            )
        } else {
            format!(
                " | {} at the ready-made size, not the map's (no sculta-tr)",
                r.ready_instead
            )
        });
    }
    if r.moved > 0 {
        out.push_str(&if tr {
            format!(" | {} tanesi çakışmasın diye biraz kaydırıldı", r.moved)
        } else {
            format!(" | {} moved a little to keep clear", r.moved)
        });
    }
    for (why, n) in &r.skipped {
        let why = if tr && why == "sculta-tr not found" {
            "sculta-tr bulunamadı".to_string()
        } else if tr && why == "no room" {
            "yer yok, başka bir şeyle çakışıyordu".to_string()
        } else {
            why.clone()
        };
        out.push_str(&if tr {
            format!(" | prop atlandı: {why} ({n})")
        } else {
            format!(" | prop skipped: {why} ({n})")
        });
    }
    for n in &r.notes {
        out.push_str(&format!("\n  note: {n}"));
    }
    Some(out)
}

/// `fl0wers props`: list the library; `--rebuild` remakes a folder's ready-made models.
fn props_cmd(args: &[String]) -> Result<(), String> {
    let (mut dir, mut sculta_tr, mut rebuild) = (None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--props-dir" => dir = Some(it.next().ok_or("--props-dir needs a folder")?.as_str()),
            "--sculta-tr" | "--forma-tr" => {
                sculta_tr = Some(it.next().ok_or("--sculta-tr needs a path")?.as_str())
            }
            "--rebuild" => rebuild = true,
            s => return Err(format!("unknown option '{s}'")),
        }
    }
    let props = prop_setup(dir, sculta_tr)?;
    println!(
        "sculta-tr: {}",
        props
            .sculta
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found (ready-made models only)".into())
    );
    for r in &props.library.rules {
        let m: Vec<String> = r.matches.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let p: Vec<String> = r
            .params
            .iter()
            .map(|(k, keys)| format!("{k}<-{}", keys.join("|")))
            .collect();
        println!(
            "{:12} {:40} {:20} {}",
            r.name,
            m.join(" "),
            r.script,
            p.join(" ")
        );
    }
    if rebuild {
        let d = dir.ok_or("--rebuild needs --props-dir (e.g. the repository's props folder)")?;
        let sculta = props
            .sculta
            .clone()
            .ok_or("--rebuild needs Sculta-TR (--sculta-tr)")?;
        let own = fl0wers_core::props::Library::load_dir(std::path::Path::new(d))
            .map_err(|e| e.to_string())?;
        let mut done = std::collections::BTreeSet::new();
        for r in &own.rules {
            if !done.insert(r.script.clone()) {
                continue;
            }
            let out =
                std::path::Path::new(d).join(std::path::Path::new(&r.script).with_extension("glb"));
            fl0wers_core::props::make_ready(&sculta, std::path::Path::new(d), r, &out)?;
            println!("made {}", out.display());
        }
    }
    Ok(())
}

fn run(args: Vec<String>) -> Result<(), String> {
    let args = with_recipe(args)?;
    let mut it = args.iter();
    match it.next().map(|s| s.as_str()) {
        None | Some("-h" | "--help" | "help") => {
            print!("{HELP}");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("fl0wers {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("build") => {}
        // (an option of build that needs no map)
        Some("--list-styles") => {
            let mut build = vec!["build".to_string()];
            build.extend(args);
            return run(build);
        }
        Some("locate") => {
            // fl0wers locate <place name>: prints lat,lon (for editor tools laying out tiles)
            let q = args[1..].join(" ");
            if q.trim().is_empty() {
                return Err("locate needs a place name".into());
            }
            let (lat, lon, name) = osmfetch::geocode(&q)?;
            println!("{lat:.7},{lon:.7}");
            eprintln!("{name}");
            return Ok(());
        }
        Some("openings") => return openings_cmd(&args[1..]),
        Some("props") => return props_cmd(&args[1..]),
        Some(other) => return Err(format!("unknown command '{other}' (try --help)")),
    }

    let mut input: Option<&String> = None;
    let mut at: Option<(f64, f64)> = None;
    let mut place: Option<&String> = None;
    let mut radius = 250.0_f64;
    let mut terrain_auto = false;
    let mut canopy = false;
    let mut footprints: Option<&String> = None;
    // on by default (the owner's choice, 2026-12-19): with no network it falls back quietly
    let mut height_grid = true;
    // whether it was asked for (then a failed download is worth a note)
    let mut height_grid_asked = false;
    let mut piap_dir: Option<&String> = None;
    let mut piap_id: Option<&String> = None;
    let mut piap_ayar: Option<&String> = None;
    let mut piap_box: Option<[f64; 4]> = None;
    let mut piap_facades = false;
    let mut piap_damage = true;
    let mut settled: Option<&String> = None;
    let auto = "auto".to_string();
    let mut pcg_out: Option<&String> = None;
    let mut allow_nc = false;
    let mut quiet = false;
    let mut props_on = true;
    let mut props_dir: Option<&String> = None;
    let mut statue_file: Option<&String> = None;
    let mut statue_wikidata = false;
    let mut statue_list: Option<&String> = None;
    let mut sculta_tr: Option<&String> = None;
    let mut interiors_around: Option<f64> = None;
    let mut save_osm: Option<&String> = None;
    let mut tile: Option<(i64, i64)> = None;
    let mut tile_size = 1000.0_f64;
    let mut chunk: Option<f64> = None;
    let mut ruin_level = 1.0_f64;
    let mut ruin_seed = 1u64;
    let mut out: Option<&String> = None;
    let mut preview: Option<&String> = None;
    let mut drop_flat_normals = false;
    let mut view = render::View::Iso;
    let mut size = 1024u32;
    let mut json = false;
    let mut focus: Option<(f64, f64, f64)> = None;
    let mut opts = BuildOptions::default();
    let mut styles_report: Option<&String> = None;
    let mut list_styles = false;
    let mut gameplay_out: Option<&String> = None;
    let mut engines: Vec<(fl0wers_core::engine::Engine, &String)> = Vec::new();
    let mut cutaway: Option<f32> = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" | "--out" => out = Some(need(&mut it, a)?),
            "-p" | "--preview" => preview = Some(need(&mut it, a)?),
            "--view" => view = need(&mut it, a)?.parse()?,
            "--size" => {
                size = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--size must be a number")?
            }
            "--default-levels" => {
                opts.guess_house_storeys = false;
                opts.default_levels = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--default-levels must be a whole number")?
            }
            "--level-height" => {
                opts.level_height = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--level-height must be a number")?
            }
            "--tree-height" => {
                opts.tree_height = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--tree-height must be a number")?
            }
            "--json" => json = true,
            "--focus" => {
                let v: Vec<f64> = need(&mut it, a)?
                    .split(',')
                    .map(|x| x.trim().parse::<f64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| "--focus must be lat,lon,radius")?;
                if v.len() != 3 || v[2] <= 0.0 {
                    return Err("--focus must be lat,lon,radius".into());
                }
                focus = Some((v[0], v[1], v[2]));
            }
            "--no-roof-guess" => opts.guess_roofs = false,
            "--no-facades" => opts.facades = false,
            "--no-ground-cover" => opts.ground_cover = false,
            "--no-lane-markings" => opts.lane_markings = false,
            "--no-sidewalks" => opts.sidewalks = false,
            "--no-guessed-styles" => opts.guess_styles = false,
            "--no-guessed-crossing-signs" => opts.guess_crossing_signs = false,
            "--no-guessed-airfield-markings" => opts.guess_airfield_markings = false,
            "--no-guessed-speed-signs" => opts.guess_speed_signs = false,
            "--no-guessed-fuel-stations" => opts.guess_fuel_stations = false,
            "--no-guessed-substations" => opts.guess_substations = false,
            "--no-guessed-switch-machines" => opts.guess_switch_machines = false,
            "--no-closed-gaps" => opts.close_gaps = false,
            "--flat-water" => opts.sink_water = false,
            "--no-guessed-minarets" => opts.guess_minarets = false,
            "--no-guessed-paving" => opts.guess_paving = false,
            "--no-guessed-big-roofs" => opts.guess_big_roofs = false,
            "--low-bridges" => opts.low_bridges = true,
            "--no-known-leans" => opts.known_leans = false,
            "--no-guessed-park-trees" => opts.guess_park_trees = false,
            "--no-guessed-stalls" => opts.guess_stalls = false,
            "--no-guessed-tables" => opts.guess_tables = false,
            "--no-guessed-shop-fronts" => opts.guess_shop_fronts = false,
            "--no-guessed-dormers" => opts.guess_dormers = false,
            "--no-row-roofs" => opts.row_roofs = false,
            "--no-nearby-roofs" => opts.nearby_roofs = false,
            "--no-nearby-storeys" => opts.nearby_storeys = false,
            "--no-known-landmarks" => opts.known_landmarks = false,
            "--no-guessed-mosques" => opts.guess_mosques = false,
            "--no-guessed-gardens" => opts.guess_gardens = false,
            "--no-guessed-house-details" => opts.guess_house_details = false,
            "--whole-file" => opts.whole_file = true,
            "--drop-flat-normals" => drop_flat_normals = true,
            "--facade-evidence" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                opts.evidence = Some(std::sync::Arc::new(fl0wers_core::evidence::parse(&text)?));
            }
            "--style-pack" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                std::sync::Arc::make_mut(&mut opts.styles)
                    .add_json(&text)
                    .map_err(|e| format!("{path}: {e}"))?;
            }
            "--styles-report" => styles_report = Some(need(&mut it, a)?),
            "--style" => opts.style_all = Some(need(&mut it, a)?.to_string()),
            "--style-for" => {
                let v = need(&mut it, a)?;
                let (w, id) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--style-for wants <way id>=<style id>, got '{v}'"))?;
                let w: i64 = w
                    .trim()
                    .parse()
                    .map_err(|_| format!("--style-for: '{w}' is not a way id"))?;
                opts.style_for.insert(w, id.trim().to_string());
            }
            "--list-styles" => list_styles = true,
            "--gameplay" => {
                gameplay_out = Some(need(&mut it, a)?);
                opts.gameplay = true;
            }
            "--interiors" => opts.interiors = true,
            "--unreal" | "--godot" | "--unity" => {
                let e = fl0wers_core::engine::Engine::parse(&a[2..]).ok_or("engine")?;
                engines.push((e, need(&mut it, a)?));
                opts.gameplay = true;
                opts.pcg = true;
            }
            "--interiors-near" => {
                let v: Vec<f64> = need(&mut it, a)?
                    .split(',')
                    .map(|x| x.trim().parse::<f64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| "--interiors-near wants lat,lon,metres".to_string())?;
                if v.len() != 3 {
                    return Err("--interiors-near wants lat,lon,metres".into());
                }
                opts.interiors = true;
                opts.interiors_near = Some(([v[0], v[1]], v[2]));
            }
            "--interiors-around" => {
                let r: f64 = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--interiors-around wants metres".to_string())?;
                opts.interiors = true;
                interiors_around = Some(r);
            }
            "--shop-file" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                let v: serde_json::Value =
                    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
                for (w, k) in v.as_object().ok_or(format!("{path}: want an object"))? {
                    let w: i64 = w
                        .parse()
                        .map_err(|_| format!("{path}: '{w}' is not a way id"))?;
                    opts.shop_for
                        .insert(w, k.as_str().unwrap_or("").to_string());
                }
            }
            "--cutaway" => {
                cutaway = Some(
                    need(&mut it, a)?
                        .parse::<f32>()
                        .map_err(|_| "--cutaway wants a height in metres".to_string())?,
                )
            }
            "--gameplay-markers" => {
                opts.gameplay = true;
                opts.gameplay_markers = true;
            }
            "--style-file" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                let v: serde_json::Value =
                    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
                for (w, id) in v
                    .as_object()
                    .ok_or(format!("{path}: want {{\"<way id>\": \"<style id>\"}}"))?
                {
                    let w: i64 = w
                        .parse()
                        .map_err(|_| format!("{path}: '{w}' is not a way id"))?;
                    let id = id
                        .as_str()
                        .ok_or(format!("{path}: style ids must be strings"))?;
                    opts.style_for.insert(w, id.to_string());
                }
            }
            "--heights" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                opts.heights = Some(std::sync::Arc::new(fl0wers_core::evidence::parse_heights(
                    &text,
                )?));
            }
            "--place" => place = Some(need(&mut it, a)?),
            "--save-osm" => save_osm = Some(need(&mut it, a)?),
            "--origin" => {
                let v = need(&mut it, a)?;
                let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() < 2 || p.len() > 3 {
                    return Err(format!(
                        "--origin wants lat,lon or lat,lon,height, got '{v}'"
                    ));
                }
                opts.origin = Some(([p[0], p[1]], p.get(2).copied()));
            }
            "--tile" => {
                let v = need(&mut it, a)?;
                let p: Vec<i64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() != 2 {
                    return Err(format!("--tile wants i,j (east, north), got '{v}'"));
                }
                tile = Some((p[0], p[1]));
            }
            "--season" => {
                let v = need(&mut it, a)?;
                opts.season = fl0wers_core::trees::Season::parse(v)
                    .ok_or(format!("--season: summer, autumn or winter, not '{v}'"))?;
            }
            "--ruin" => {
                let v = need(&mut it, a)?;
                let preset = fl0wers_core::ruin::Ruin::parse(v)
                    .ok_or(format!("--ruin: aged, abandoned or apocalyptic, not '{v}'"))?;
                opts.ruin = Some(fl0wers_core::ruin::Ruin {
                    preset,
                    level: 1.0,
                    seed: 1,
                });
            }
            "--ruin-level" => {
                ruin_level = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--ruin-level wants a number from 0 to 1".to_string())?;
            }
            "--ruin-seed" => {
                ruin_seed = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--ruin-seed wants a whole number".to_string())?;
            }
            "--chunk" => {
                let c: f64 = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--chunk wants metres".to_string())?;
                if !(25.0..=2000.0).contains(&c) {
                    return Err("--chunk must be between 25 and 2000 m".into());
                }
                chunk = Some(c);
            }
            "--tile-size" => {
                tile_size = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--tile-size wants metres".to_string())?;
                if !(100.0..=2000.0).contains(&tile_size) {
                    return Err("--tile-size must be between 100 and 2000 m".into());
                }
            }
            "--at" => {
                let v = need(&mut it, a)?;
                let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() != 2 {
                    return Err(format!("--at wants lat,lon, got '{v}'"));
                }
                at = Some((p[0], p[1]));
            }
            "--radius" => {
                radius = need(&mut it, a)?
                    .parse()
                    .map_err(|_| "--radius wants metres".to_string())?;
                if !(30.0..=1000.0).contains(&radius) {
                    return Err("--radius must be between 30 and 1000 m".into());
                }
            }
            "--keep-surface" => opts.clean_ground = false,
            "--canopy" => canopy = true,
            "--footprints" => footprints = Some(need(&mut it, a)?),
            "--piap" => piap_dir = Some(need(&mut it, a)?),
            "--piap-id" => piap_id = Some(need(&mut it, a)?),
            "--piap-ayar" => piap_ayar = Some(need(&mut it, a)?),
            "--piap-facades" => piap_facades = true,
            "--piap-no-damage" => piap_damage = false,
            "--piap-box" => {
                let v = need(&mut it, a)?;
                let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() != 4 || p[0] >= p[2] || p[1] >= p[3] {
                    return Err(format!("--piap-box wants south,west,north,east, got '{v}'"));
                }
                piap_box = Some([p[0], p[1], p[2], p[3]]);
            }
            "--height-grid" => {
                height_grid_asked = true;
                height_grid = match need(&mut it, a)?.as_str() {
                    "auto" | "gem15" | "on" => true,
                    "off" => false,
                    v => return Err(format!("--height-grid must be auto or off, got '{v}'")),
                }
            }
            "--noncommercial" => allow_nc = true,
            "--quiet" => quiet = true,
            "--props" => {
                props_on = match need(&mut it, a)?.as_str() {
                    "on" | "yes" | "1" | "true" => true,
                    "off" | "no" | "0" | "false" => false,
                    v => return Err(format!("--props must be on or off, got '{v}'")),
                }
            }
            "--props-dir" => props_dir = Some(need(&mut it, a)?),
            "--heykel-ayari" | "--statues" => statue_file = Some(need(&mut it, a)?),
            "--heykel-wikidata" | "--statues-wikidata" => statue_wikidata = true,
            "--heykel-listesi" | "--statues-list" => statue_list = Some(need(&mut it, a)?),
            "--sculta-tr" | "--forma-tr" => sculta_tr = Some(need(&mut it, a)?),
            "--pcg" => {
                pcg_out = Some(need(&mut it, a)?);
                opts.pcg = true;
            }
            "--settled" => settled = Some(need(&mut it, a)?),
            "--built-by" => {
                let v = need(&mut it, a)?;
                let y: u16 = v.parse().ok().filter(|y| (1985..=2015).contains(y)).ok_or_else(|| {
                    format!("--built-by wants a year from 1985 to 2015 (the data's span), got '{v}'")
                })?;
                opts.built_by = Some(y);
            }
            "--fresh" => osmfetch::FRESH.store(true, std::sync::atomic::Ordering::Relaxed),
            "--terrain" if it.clone().next().map(|x| x.as_str()) == Some("auto") => {
                it.next();
                terrain_auto = true;
            }
            "--terrain" => {
                let path = need(&mut it, a)?;
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                let mut t = fl0wers_core::terrain::Terrain::parse_asc(&text)?;
                let side = std::path::Path::new(path.as_str()).with_extension("source.txt");
                t.source = std::fs::read_to_string(&side).unwrap_or_default();
                opts.terrain = Some(std::sync::Arc::new(t));
            }
            "--facade-detail" => {
                opts.facade_detail = match need(&mut it, a)?.as_str() {
                    "full" => fl0wers_core::facade::Detail::Full,
                    "low" => fl0wers_core::facade::Detail::Low,
                    v => return Err(format!("--facade-detail must be full or low, got '{v}'")),
                }
            }
            s if s.starts_with('-') => return Err(format!("unknown option '{s}'")),
            _ if input.is_none() => input = Some(a),
            s => return Err(format!("unexpected argument '{s}'")),
        }
    }
    if list_styles {
        for s in opts.styles.styles.values() {
            println!("{:20} {}\n{:20} {}", s.id, s.name, "", s.about);
        }
        return Ok(());
    }
    for id in opts.style_all.iter().chain(opts.style_for.values()) {
        if !opts.styles.styles.contains_key(id) {
            return Err(format!("unknown style '{id}' (see --list-styles)"));
        }
    }
    if props_on {
        opts.props = Some(std::sync::Arc::new(prop_setup(
            props_dir.map(|s| s.as_str()),
            sculta_tr.map(|s| s.as_str()),
        )?));
    }
    if let Some(r) = opts.ruin.as_mut() {
        r.level = ruin_level.clamp(0.0, 1.0);
        r.seed = ruin_seed;
    }
    if let Some((i, j)) = tile {
        // one square of a grid laid out from the origin: neighbours meet edge to edge
        let (o, _) = opts.origin.ok_or("--tile needs --origin")?;
        let pr = fl0wers_core::build::Projection::new(o[0], o[1]);
        let c = pr.latlon(i as f64 * tile_size, j as f64 * tile_size);
        at = Some((c[0], c[1]));
        radius = tile_size / 2.0;
        opts.tile_exact = true;
        if !json {
            println!(
                "tile {i},{j}: {tile_size:.0} m square around {:.5}, {:.5}",
                c[0], c[1]
            );
        }
    }
    if let Some(q) = place {
        let (lat, lon, name) = osmfetch::geocode(q)?;
        if !json {
            println!("place: {name} ({lat:.5}, {lon:.5})");
        }
        at = Some((lat, lon));
    }
    if !(64..=4096).contains(&size) {
        return Err("--size must be between 64 and 4096".into());
    }

    let t0 = Instant::now();
    let xml = match (input, at) {
        (Some(input), _) => {
            std::fs::read_to_string(input).map_err(|e| format!("cannot read {input}: {e}"))?
        }
        (None, Some((lat, lon))) => {
            opts.clip = Some(([lat, lon], radius));
            let (x, server) = osmfetch::fetch(lat, lon, radius)?;
            if let Some(tok) = osmfetch::mapillary_token() {
                match osmfetch::street_objects(lat, lon, radius, &tok) {
                    Ok(v) => {
                        opts.street_objects = v
                            .iter()
                            .filter_map(|(ll, val)| {
                                fl0wers_core::features::tags_for_detection(val).map(|t| (*ll, t))
                            })
                            .collect();
                        if !json {
                            println!(
                                "street photos: {} objects located by Mapillary, {} usable",
                                v.len(),
                                opts.street_objects.len()
                            );
                        }
                    }
                    Err(e) => eprintln!("note: {e}"),
                }
            }
            if !json {
                println!("map: {radius:.0} m around {lat:.5}, {lon:.5} from {server}");
            }
            x
        }
        (None, None) => return Err("missing <input.osm> (or --place / --at)".into()),
    };
    if let Some(p) = save_osm {
        std::fs::write(p, &xml).map_err(|e| format!("cannot write {p}: {e}"))?;
    }
    if let Some(r) = interiors_around {
        // Around the downloaded point, or the middle of the file's map.
        let c = match at {
            Some((la, lo)) => [la, lo],
            None => {
                let b = dem::osm_bbox(&xml).ok_or("the map has no nodes")?;
                [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
            }
        };
        opts.interiors_near = Some((c, r));
    }
    if terrain_auto {
        // the area asked for (not every node: outlines can reach over half a continent)
        let bbox = match opts.clip {
            Some((c, r)) => osmfetch::bbox(c[0], c[1], r * 1.1),
            None => dem::osm_bbox(&xml).ok_or("terrain: the map has no nodes")?,
        };
        let cache = std::env::temp_dir().join("fl0wers-dem");
        opts.terrain = Some(std::sync::Arc::new(dem::terrain_for(bbox, 150.0, &cache)?));
    }
    if let Some(h) = opts.heights.as_ref().filter(|h| h.noncommercial()) {
        if !allow_nc {
            return Err(format!(
                "the heights file is licensed {} (no commercial use). Add --noncommercial to use it anyway; the level is then marked non-commercial and must not go into a product that is sold",
                h.licence
            ));
        }
        eprintln!(
            "WARNING: building heights licensed {} - this level is for non-commercial use only",
            h.licence
        );
    }
    if let Some(src) = settled.or(opts.built_by.map(|_| &auto)) {
        let bbox = match opts.clip {
            Some((c, r)) => {
                let (dla, dlo) = (
                    r * 1.1 / 111_195.0,
                    r * 1.1 / (111_195.0 * c[0].to_radians().cos()),
                );
                [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
            }
            None => dem::osm_bbox(&xml).ok_or("settled: the map has no nodes")?,
        };
        let got = if src == "auto" {
            wsffetch::settled_for(bbox, &std::env::temp_dir().join("fl0wers-wsf"))
        } else {
            wsffetch::read(std::path::Path::new(src.as_str()), bbox)
        };
        match got {
            Ok(g) => opts.settled = Some(std::sync::Arc::new(g)),
            Err(e) => eprintln!("note: {e}; styles from the map only"),
        }
    }
    // PIAP scene: the area, centred; level data on; the game dresses facades itself
    let piap_area = if piap_dir.is_some() {
        let b = match (piap_box, opts.clip) {
            (Some(b), _) => b,
            (None, Some((c, r))) => {
                let (dla, dlo) = (r / 111_195.0, r / (111_195.0 * c[0].to_radians().cos()));
                [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
            }
            (None, None) => dem::osm_bbox(&xml).ok_or("--piap: the map has no nodes")?,
        };
        if opts.origin.is_none() {
            opts.origin = Some(([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], None));
        }
        opts.pcg = true;
        opts.cover = Some(b);
        if !piap_facades {
            opts.facades = false;
        }
        Some(b)
    } else {
        None
    };
    if let Some(src) = footprints {
        let bbox = match opts.clip {
            Some((c, r)) => {
                let (dla, dlo) = (
                    r * 1.05 / 111_195.0,
                    r * 1.05 / (111_195.0 * c[0].to_radians().cos()),
                );
                [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
            }
            None => dem::osm_bbox(&xml).ok_or("footprints: the map has no nodes")?,
        };
        let got = if src == "auto" {
            msfetch::footprints_for(bbox, &std::env::temp_dir().join("fl0wers-msb"))
                .map(|l| (l, msfetch::CREDIT.to_string(), "microsoft"))
        } else {
            std::fs::read(src.as_str())
                .map_err(|e| format!("cannot read {src}: {e}"))
                .and_then(|b| {
                    let text = if b.starts_with(&[0x1f, 0x8b]) {
                        msfetch::gunzip(&b)?
                    } else {
                        b
                    };
                    Ok((
                        fl0wers_core::footprints::parse_geojsonl(
                            &String::from_utf8_lossy(&text),
                            bbox,
                        ),
                        format!(
                            "building footprints from {}",
                            std::path::Path::new(src.as_str())
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("a file")
                        ),
                        "file",
                    ))
                })
        };
        match got {
            Ok((list, credit, label)) => {
                opts.footprints = Some(std::sync::Arc::new(fl0wers_core::build::ExtraFootprints {
                    list,
                    label: label.to_string(),
                    credit,
                }))
            }
            Err(e) => eprintln!("note: {e}; buildings from the map only"),
        }
    }
    if height_grid {
        let bbox = match opts.clip {
            Some((c, r)) => {
                let (dla, dlo) = (
                    r * 1.05 / 111_195.0,
                    r * 1.05 / (111_195.0 * c[0].to_radians().cos()),
                );
                Some([c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo])
            }
            None => dem::osm_bbox(&xml),
        };
        // (a map with no nodes has nothing to read heights for)
        if let Some(bbox) = bbox {
            match gemfetch::grid_for(bbox, &std::env::temp_dir().join("fl0wers-gem")) {
                Ok(g) => opts.height_grid = Some(std::sync::Arc::new(g)),
                Err(e)
                    if height_grid_asked
                        || !(e.starts_with(gemfetch::OFFLINE)
                            || e.starts_with(gemfetch::NOT_COVERED)) =>
                {
                    eprintln!("note: {e}; heights from the map and guesses only")
                }
                Err(_) => {}
            }
        }
    }
    if canopy {
        // the requested area (not every node: long ways reach far)
        let bbox = match opts.clip {
            Some((c, r)) => {
                let (dla, dlo) = (
                    r * 1.1 / 111_195.0,
                    r * 1.1 / (111_195.0 * c[0].to_radians().cos()),
                );
                [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
            }
            // (a PIAP scene knows its own box: the map file often reaches far past it)
            None => match piap_area {
                Some(b) => b,
                None => dem::osm_bbox(&xml).ok_or("canopy: the map has no nodes")?,
            },
        };
        let cache = std::env::temp_dir().join("fl0wers-chm");
        match chmfetch::canopy_for(bbox, 20.0, &cache) {
            Ok(c) => opts.canopy = Some(std::sync::Arc::new(c)),
            Err(e) => eprintln!("note: {e}; trees from the map only"),
        }
    }
    // statues: the settings file, and what Wikidata says about each
    if let Some(props) = opts.props.as_mut().and_then(std::sync::Arc::get_mut) {
        if let Some(f) = statue_file {
            let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
            props.statues = fl0wers_core::statue::Settings::parse(&text)?;
        }
        if statue_wikidata {
            let osm = fl0wers_core::osm::parse(&xml).map_err(|e| e.to_string())?;
            let mut ids: Vec<String> = osm
                .nodes
                .values()
                .map(|n| &n.tags)
                .chain(osm.ways.iter().map(|w| &w.tags))
                .filter(|t| {
                    t.contains_key("historic")
                        || t.contains_key("memorial")
                        || t.get("tourism").is_some_and(|v| v == "artwork")
                })
                .filter_map(|t| t.get("wikidata").cloned())
                .collect();
            ids.sort();
            ids.dedup();
            match wdfetch::facts_for(&ids, &std::env::temp_dir().join("fl0wers-wikidata")) {
                Ok(f) => props.statues.wikidata = f,
                Err(e) => eprintln!("note: Wikidata: {e}; statues from the map only"),
            }
        }
    }
    let (mut scene, st) = build_from_osm(&xml, &opts).map_err(|e| e.to_string())?;
    if let (Some(f), Some(r)) = (statue_list, st.props.as_ref()) {
        std::fs::write(f, fl0wers_core::statue::Settings::template(&r.statues))
            .map_err(|e| format!("{f}: {e}"))?;
    }
    if let (Some(dir), Some(bbox)) = (piap_dir, piap_area) {
        let id = piap_id
            .map(|s| s.as_str())
            .or_else(|| {
                std::path::Path::new(dir.as_str())
                    .file_name()
                    .and_then(|n| n.to_str())
            })
            .unwrap_or("sahne")
            .to_string();
        let settings: serde_json::Value = match piap_ayar {
            Some(f) => serde_json::from_str(
                &std::fs::read_to_string(f.as_str())
                    .map_err(|e| format!("cannot read {f}: {e}"))?,
            )
            .map_err(|e| format!("{f}: {e}"))?,
            None => serde_json::Value::Null,
        };
        let files = fl0wers_core::piap::export(&scene, &id, bbox, &settings, piap_damage)?;
        let d = std::path::Path::new(dir.as_str());
        std::fs::create_dir_all(d).map_err(|e| format!("{dir}: {e}"))?;
        for (name, bytes) in [
            (format!("{id}.json"), files.json.as_bytes()),
            (format!("{id}.bin"), &files.mesh[..]),
            (format!("{id}_bina.bin"), &files.buildings[..]),
            (format!("{id}_agac.bin"), &files.trees[..]),
        ] {
            std::fs::write(d.join(&name), bytes).map_err(|e| format!("{name}: {e}"))?;
        }
        let r = &files.report;
        eprintln!(
            "piap: {id} -> {dir}: {} building records, {} trees, {} game buildings, {} sections in {} tiles, {:.0}% of the walking grid blocked",
            r.records, r.trees, r.game_buildings, r.sections, r.tiles, r.blocked_share * 100.0
        );
        if r.states[1] + r.states[2] > 0 {
            eprintln!(
                "piap: war damage: {} intact, {} damaged, {} ruined",
                r.states[0], r.states[1], r.states[2]
            );
        }
        if let Some(y) = opts.built_by {
            eprintln!(
                "piap: built by {y}: {} newer buildings left out",
                st.newer_dropped
            );
        }
    }
    if let serde_json::Value::Object(m) = &mut scene.extras {
        m.insert("recipe".into(), recipe_of(&args[1..]));
    }
    let scene = match chunk {
        Some(c) => scene.chunked(c),
        None => scene,
    };
    let t_build = t0.elapsed();

    if let (Some(p), Some(doc)) = (pcg_out, scene.pcg.as_ref()) {
        std::fs::write(p, serde_json::to_string(doc).unwrap_or_default())
            .map_err(|e| format!("cannot write {p}: {e}"))?;
    }
    if let Some(path) = out {
        // straight into the file, not into one more buffer as big as the level first
        glb::write_file(
            std::path::Path::new(path),
            &scene,
            glb::PropNodes::Instances,
            drop_flat_normals,
        )
        .map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    if opts.interiors && !json {
        println!(
            "interiors: {} enterable buildings ({} L-shaped, {} big or odd-shaped{}), {} floors, {} rooms; shops: {} from the map, {} from photos, {} chosen{}",
            st.interiors,
            st.interiors_l,
            st.interiors_big,
            st.programs.iter().map(|(k, n)| format!(", {k} {n}")).collect::<String>(),
            st.interior_floors,
            st.rooms,
            st.shops[0],
            st.shops[1],
            st.shops[2],
            if st.shop_kinds.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    st.shop_kinds
                        .iter()
                        .map(|(k, n)| format!("{k} {n}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        );
    }
    if let (Some(path), Some(g)) = (gameplay_out, scene.gameplay.as_ref()) {
        let text = serde_json::to_string(&g.to_json(st.centre, st.terrain_base.is_some()))
            .unwrap_or_default();
        std::fs::write(path, text).map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    for (e, dir) in &engines {
        let files = fl0wers_core::engine::write_package(
            *e,
            &scene,
            st.centre,
            st.terrain_base,
            std::path::Path::new(dir),
        )
        .map_err(|err| format!("cannot write the {} package in {dir}: {err}", e.name()))?;
        if !json {
            println!(
                "{} package: {}",
                e.name(),
                files
                    .iter()
                    .map(|f| f.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    if let Some(path) = styles_report {
        let rows: Vec<serde_json::Value> = st
            .style_choices
            .iter()
            .map(|(way, c)| serde_json::json!({"way": way, "style": c.style, "confidence": c.confidence, "reason": c.reason}))
            .collect();
        let text = serde_json::to_string_pretty(&serde_json::json!({"buildings": rows}))
            .unwrap_or_default();
        std::fs::write(path, text).map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    if let Some(path) = preview {
        let f = focus.map(|(lat, lon, r)| {
            let xy = fl0wers_core::build::Projection::new(st.centre[0], st.centre[1]).xy(lat, lon);
            ([xy[0] as f32, xy[1] as f32], r as f32)
        });
        let cut = cutaway.map(|z| scene.cutaway(z));
        let rgb = render::render_focus(cut.as_ref().unwrap_or(&scene), view, size, f);
        std::fs::write(path, render::to_png(&rgb, size, &scene.attribution))
            .map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    let total = t0.elapsed();

    if json {
        println!(
            "{{\"ok\":true,\"build_ms\":{:.2},\"total_ms\":{:.2},\"buildings\":{},\"skipped_buildings\":{},\"heights\":{{\"tag\":{},\"levels\":{},\"town_guessed\":{},\"default\":{}}},\"roads\":{},\"road_km\":{:.3},\"trees\":{},\"tris\":{},\"size_m\":[{:.1},{:.1},{:.1}],\"building_parts\":{},\"outlines_hidden_by_parts\":{},\"courtyards\":{},\"roofs\":{{{}}},\"roofs_from_tag\":{},\"roofs_guessed\":{},\"roofs_simplified\":{},\"facade\":{{\"windows\":{},\"doors\":{},\"shop_windows\":{},\"balconies\":{},\"blind_walls\":{}}}}}",
            t_build.as_secs_f64() * 1e3, total.as_secs_f64() * 1e3, st.buildings, st.skipped_buildings,
            st.heights_from_tag, st.heights_from_levels, st.heights_town_guessed, st.heights_default, st.roads, st.road_km, st.trees, st.tris,
            st.size_m[0], st.size_m[1], st.size_m[2], st.building_parts, st.outlines_hidden_by_parts, st.courtyards,
            st.roofs.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect::<Vec<_>>().join(","),
            st.roofs_from_tag, st.roofs_guessed, st.roofs_simplified,
            st.windows, st.doors, st.shop_windows, st.balconies, st.blind_walls
        );
    } else {
        println!(
            "OK [{:.1} ms build, {:.1} ms total] buildings={} roads={} ({:.2} km) trees={} tris={} size={:.0}x{:.0}x{:.0} m",
            t_build.as_secs_f64() * 1e3, total.as_secs_f64() * 1e3, st.buildings + st.outlines_hidden_by_parts, st.roads, st.road_km, st.trees,
            st.tris, st.size_m[0], st.size_m[1], st.size_m[2]
        );
        if !quiet {
            if let Some(note) = credit_note() {
                println!("{note}");
            }
        }
        println!(
            "heights: {} from height tag, {} from building:levels, {} from another dataset, {} from the height grid ({} dropped as too tall for the style), {} guessed by footprint (town blocks, 4-7 storeys; --no-guessed-styles leaves them at the default), {} default{}",
            st.heights_from_tag,
            st.heights_from_levels,
            st.heights_from_dataset,
            st.heights_from_grid,
            st.heights_dataset_rejected,
            st.heights_town_guessed,
            st.heights_default,
            if st.skipped_buildings > 0 {
                format!(" | skipped {} unusable footprints", st.skipped_buildings)
            } else {
                String::new()
            }
        );
        println!(
            "shapes: {} parts ({} outlines drawn by their parts), {} courtyards | roofs: {} | {} from tag, {} guessed, {} simplified",
            st.building_parts, st.outlines_hidden_by_parts, st.courtyards,
            st.roofs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "),
            st.roofs_from_tag, st.roofs_guessed, st.roofs_simplified
        );
        if opts.facades {
            println!(
                "styles: {} | {} drawn plain because the map says too little",
                st.styles
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                st.styles_unsure
            );
            // the guessed styles, by style
            let mut guessed: std::collections::BTreeMap<&str, usize> = Default::default();
            for (_, c) in st
                .style_choices
                .iter()
                .filter(|(_, c)| c.reason.starts_with("guessed"))
            {
                *guessed.entry(c.style.as_str()).or_default() += 1;
            }
            if !guessed.is_empty() {
                let what = |s: &str| match s {
                    "town_block" => "Turkish town blocks of flats, from footprint and neighbours",
                    "house" => "houses, measured low from above and small",
                    "industrial" => "warehouses or workshops, measured low from above and big",
                    "apartment" | "shop_apartment" => {
                        "tall buildings in a historic quarter, measured from above"
                    }
                    _ => "",
                };
                println!(
                    "  guessed: {}; --no-guessed-styles draws them plain (or as old houses in a historic quarter)",
                    guessed
                        .iter()
                        .map(|(s, n)| format!("{n} {s} ({})", what(s)))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            println!(
                "facades: {} windows, {} doors, {} shop windows, {} balconies, {} blind party walls",
                st.windows, st.doors, st.shop_windows, st.balconies, st.blind_walls
            );
            if !st.tree_species.is_empty() {
                println!(
                    "trees: {}",
                    st.tree_species
                        .iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            if let Some(y) = opts.built_by {
                println!(
                    "built by {y}: {} newer buildings left out",
                    st.newer_dropped
                );
            }
            if let Some(f) = st.footprints {
                println!(
                    "footprints: {} buildings added from satellite outlines ({} already on the map, {} unusable, {} bridges over water)",
                    f.added, f.on_map, f.dropped, f.bridges
                );
            }
            if st.trees_from_canopy + st.tree_heights_from_canopy > 0 {
                println!(
                    "trees: {} added from the canopy height map, {} map trees got their measured height",
                    st.trees_from_canopy, st.tree_heights_from_canopy
                );
            }
            if let Some(r) = &st.ruin {
                println!(
                    "ruin: {} buildings collapsed ({} rubble pieces), ivy on {} walls, {} windows broken, {} cracks, {} potholes, {} cars, {} minibuses, {} burnt wrecks, {} barricades, {} litter, {} plants",
                    r.collapsed, r.rubble, r.ivy_walls, r.broken_windows, r.cracks, r.potholes, r.cars, r.minibuses, r.burnt, r.barricades, r.litter, r.plants
                );
            }
            if st.on_bridges > 0 {
                println!(
                    "bridges: {} buildings stand on a bridge deck",
                    st.on_bridges
                );
            }
            if let Some(line) = st.props.as_ref().and_then(props_line) {
                println!("{line}");
            }
            if !st.features.is_empty() {
                println!(
                    "also on the map: {}",
                    st.features
                        .iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        if let Some(b) = st.terrain_base {
            println!(
                "terrain: ground at the centre {:.0} m above sea level, {:.1} m relief across the level, {} buildings on a slope",
                b, st.terrain_relief, st.buildings_on_slope
            );
            if let Some(c) = st.ground_cleaned {
                if c.masked > 0.0 {
                    println!(
                        "terrain: roofs and tree tops removed from the height data - {:.0}% of the grid under buildings/woods, ground lowered {:.1} m on average, {:.1} m at most",
                        c.masked * 100.0, c.mean_drop, c.max_drop
                    );
                }
            }
            if st.terrain_points_outside > 0 {
                println!("terrain: note - part of the level lies outside the height grid ({} sampled points held at the edge height); cut a larger grid", st.terrain_points_outside);
            }
        } else if opts.terrain.is_some() {
            println!("terrain: the height grid does not cover this area; ground left flat");
        }
        let gc = st.ground_cover;
        if gc.grass + gc.dry_grass + gc.rock > 0 {
            println!(
                "ground cover: {} m2 grass, {} m2 dry grass, {} m2 rock on the open ground ({})",
                gc.grass,
                gc.dry_grass,
                gc.rock,
                if st.terrain_base.is_some() {
                    "placed by the ground's slope and hollows"
                } else {
                    "no terrain: placed by noise only"
                }
            );
        }
        if st.sea_m2 > 0.0 {
            println!(
                "sea: {:.2} km² (on the sea side of the map's coastline)",
                st.sea_m2 / 1e6
            );
        }
        if st.far_nodes_dropped > 0 {
            eprintln!(
                "warning: {} point(s) far away from the rest of the map left out (more than three times as far from its middle as nearly all the others; they would stretch the level over a huge area and stall the build)",
                st.far_nodes_dropped
            );
        }
        if st.clipped_to_bounds {
            println!("area: the file's <bounds>, a little wider (anything past it left out); --whole-file keeps everything");
        }
        if !st.road_surfaces.is_empty() {
            println!(
                "road surfaces other than asphalt (from the map's surface tag, else by road type): {}",
                st.road_surfaces
                    .iter()
                    .map(|(k, v)| format!("{} {v}", k.replace('_', " ")))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if st.rooftop.iter().sum::<usize>() > 0 {
            println!(
                "rooftops (guessed, Turkish blocks of flats): {} solar water heaters, {} water tanks, {} TV antennas; --no-guessed-styles leaves them off",
                st.rooftop[0], st.rooftop[1], st.rooftop[2]
            );
        }
        if st.sidewalk_km > 0.0 {
            println!(
                "sidewalks: {:.1} km ({:.1} km where the map gives them, {:.1} km on street sides lined with buildings)",
                st.sidewalk_km,
                st.sidewalk_km_mapped,
                st.sidewalk_km - st.sidewalk_km_mapped
            );
        }
        if st.lane_marking_km > 0.0 {
            println!(
                "lane markings: {:.1} km of lines ({:.1} km where the map gives lanes, {:.1} km on main roads by their class alone); stopped at junctions and crossings",
                st.lane_marking_km,
                st.lane_marking_km_mapped,
                st.lane_marking_km - st.lane_marking_km_mapped
            );
        }
        if opts.evidence.is_some() {
            println!(
                "photos: {} walls built from street photos ({} anchored at true positions), {} windows, {} balconies, {} relief blocks, {} buildings got their storey count from photos",
                st.walls_from_photo, st.walls_anchored, st.windows_from_photo, st.balconies_from_photo, st.relief_blocks, st.heights_from_photo
            );
            if let Some(n) = opts
                .evidence
                .as_ref()
                .map(|e| e.low_confidence)
                .filter(|n| *n > 0)
            {
                println!(
                    "photos: {n} walls rated low confidence (tier C) were left to the style pack"
                );
            }
        }
        if opts.evidence.is_some() || st.terrain_base.is_some() || st.heights_from_dataset > 0 {
            println!("attribution: {}", scene.attribution);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_styles_are_listed_without_a_map() {
        assert!(run(s(&["--list-styles"])).is_ok());
        assert!(run(s(&["build", "--list-styles"])).is_ok());
        assert!(run(s(&["--no-such-thing"])).is_err());
    }

    #[test]
    fn a_recipe_keeps_the_height_grid_setting_and_an_old_one_rebuilds_without_it() {
        // a new recipe says the grid was on, even when nobody asked for it
        let r = recipe_of(&s(&["build", "a.osm", "-o", "a.glb"]));
        let args: Vec<&str> = r["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        assert_eq!(args, ["build", "a.osm", "--height-grid", "auto"]);
        // one that names it keeps it
        let r = recipe_of(&s(&["build", "a.osm", "--height-grid", "off"]));
        assert_eq!(r["args"].as_array().unwrap().len(), 4);
        // an old recipe (made when the grid was off unless asked) is rebuilt with it off
        let dir = std::env::temp_dir().join(format!("fl0wers-recipe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.json");
        std::fs::write(&old, r#"{"fl0wers": "0.10.0", "args": ["build", "a.osm"]}"#).unwrap();
        let out = with_recipe(s(&["fl0wers", "--recipe", old.to_str().unwrap()])).unwrap();
        assert_eq!(
            out,
            s(&["fl0wers", "build", "a.osm", "--height-grid", "off"])
        );
        // a new one replays as stored
        let new = dir.join("new.json");
        std::fs::write(
            &new,
            serde_json::to_string(&recipe_of(&s(&["build", "a.osm"]))).unwrap(),
        )
        .unwrap();
        let out = with_recipe(s(&["fl0wers", "--recipe", new.to_str().unwrap()])).unwrap();
        assert_eq!(
            out,
            s(&["fl0wers", "build", "a.osm", "--height-grid", "auto"])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
