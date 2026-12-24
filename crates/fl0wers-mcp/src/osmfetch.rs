// SPDX-License-Identifier: MIT OR Apache-2.0
//! Download OpenStreetMap data around a point.
//!
//! Overpass (made for reading map data) is tried first, with only what Fl0wers uses:
//! buildings and building parts, roads and paths, trees, places of worship, and the
//! historic objects, heritage sites and museums that tell a historic quarter. If no
//! Overpass server answers, the main OSM API (everything in the box, small areas only)
//! is the fallback. Set FL0WERS_OVERPASS to use another Overpass server.
//!
//! Several public Overpass mirrors are known. They are tried best first (by their record of
//! answers and speed, kept next to the cache); if the best one has not answered within a few
//! seconds the next one is asked too, and the first good answer wins. Answers are cached for a
//! week (FL0WERS_OSM_CACHE=off to skip the cache).

use std::time::Duration;

const UA: &str = concat!(
    "fl0wers-mcp/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/cykaan/fl0wers)"
);
const OVERPASS: [&str; 5] = [
    "https://overpass-api.de/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.openstreetmap.fr/api/interpreter",
];
/// How long to wait for one mirror before asking the next one as well.
const HEDGE: Duration = Duration::from_secs(8);
const CACHE_DAYS: u64 = 7;
/// Skip cached answers for this run (the new answer is still cached).
pub static FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn cache_dir() -> Option<std::path::PathBuf> {
    if std::env::var("FL0WERS_OSM_CACHE").is_ok_and(|v| v == "off" || v == "0") {
        return None;
    }
    let d = std::env::temp_dir().join("fl0wers-osm");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

/// Per mirror: (answers, failures, mean seconds of the answers).
type Record = std::collections::BTreeMap<String, (u32, u32, f64)>;

fn load_record(dir: Option<&std::path::Path>) -> Record {
    let Some(d) = dir else { return Record::new() };
    let Ok(t) = std::fs::read_to_string(d.join("mirrors.txt")) else {
        return Record::new();
    };
    t.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((
                f.first()?.to_string(),
                (
                    f.get(1)?.parse().ok()?,
                    f.get(2)?.parse().ok()?,
                    f.get(3)?.parse().ok()?,
                ),
            ))
        })
        .collect()
}

fn save_record(dir: Option<&std::path::Path>, r: &Record) {
    if let Some(d) = dir {
        let t: String = r
            .iter()
            .map(|(k, (a, f, s))| format!("{k}\t{a}\t{f}\t{s:.2}\n"))
            .collect();
        let _ = std::fs::write(d.join("mirrors.txt"), t);
    }
}

/// Lower is better: slow or failing mirrors sink, unknown ones sit in the middle.
fn score(r: &Record, url: &str) -> f64 {
    match r.get(url) {
        Some((a, f, s)) => {
            let n = (a + f) as f64;
            let fail = (*f as f64 + 0.5) / (n + 1.0);
            s.max(1.0) * (1.0 + 4.0 * fail)
        }
        None => 15.0,
    }
}

/// Ask the mirrors best first, adding the next one every HEDGE seconds; first good answer wins.
fn race(servers: &[String], q: &str, rec: &mut Record) -> Result<(String, String), Vec<String>> {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel::<(usize, Result<String, String>, f64)>();
    let mut started = 0;
    let mut done = 0;
    let mut errs = Vec::new();
    let start = |i: usize| {
        let tx = tx.clone();
        let url = format!("{}?data={q}", servers[i]);
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let r = get(&agent(), &url);
            let _ = tx.send((i, r, t.elapsed().as_secs_f64()));
        });
    };
    while done < servers.len() {
        if started < servers.len() && started == done {
            start(started);
            started += 1;
        }
        let msg = if started < servers.len() {
            rx.recv_timeout(HEDGE)
        } else {
            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match msg {
            Ok((i, Ok(x), secs)) => {
                let e = rec.entry(servers[i].clone()).or_insert((0, 0, 0.0));
                e.2 = (e.2 * e.0 as f64 + secs) / (e.0 + 1) as f64;
                e.0 += 1;
                return Ok((x, host(&servers[i])));
            }
            Ok((i, Err(e), _)) => {
                rec.entry(servers[i].clone()).or_insert((0, 0, 0.0)).1 += 1;
                errs.push(format!("{}: {e}", host(&servers[i])));
                done += 1;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // the ones running are slow: ask one more as well
                if started < servers.len() {
                    start(started);
                    started += 1;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if started < servers.len() && started == done {
            continue;
        }
    }
    Err(errs)
}

/// Bounding box (south, west, north, east) of a circle of `r` metres.
pub fn bbox(lat: f64, lon: f64, r: f64) -> [f64; 4] {
    let dlat = r / 111_195.0;
    let dlon = dlat / lat.to_radians().cos().max(0.01);
    [lat - dlat, lon - dlon, lat + dlat, lon + dlon]
}

/// Landforms mapped as areas over whole regions, none of them drawn: asked for with the rest,
/// a street by the Bosphorus brings the outline of the Balkans along (400,000 points, 37 MB).
const BIG_LANDFORMS: &str = "^(peninsula|strait|bay|gulf|sound|isthmus|cape|archipelago|mountain_range|plateau|desert|valley)$";

/// How far past the area the coastline is asked for, in metres.
const COAST_MARGIN: f64 = 2000.0;

pub fn overpass_query(b: [f64; 4]) -> String {
    let text = |b: [f64; 4]| format!("{:.7},{:.7},{:.7},{:.7}", b[0], b[1], b[2], b[3]);
    let bb = text(b);
    // the coastline from farther out: it is mapped in pieces, and where the one that crosses
    // the area ends just past its edge the land beyond would be taken for sea
    let (mid, k) = ((b[0] + b[2]) / 2.0, COAST_MARGIN / 111_195.0);
    let kx = k / mid.to_radians().cos().max(0.01);
    let coast = text([b[0] - k, b[1] - kx, b[2] + k, b[3] + kx]);
    format!(
        "[out:xml][timeout:90];(way[\"building\"]({bb});way[\"building:part\"]({bb});relation[\"building\"]({bb});relation[\"building:part\"]({bb});\
         way[\"bridge:support\"]({bb});relation[\"highway\"][\"type\"=\"multipolygon\"]({bb});\
         relation[\"type\"=\"multipolygon\"][\"building\"]({bb});way[\"highway\"]({bb});node[\"natural\"=\"tree\"]({bb});\
         nwr[\"historic\"]({bb});nwr[\"heritage\"]({bb});nwr[\"tourism\"~\"^(museum|attraction|artwork)$\"]({bb});\
         nwr[\"amenity\"]({bb});nwr[\"shop\"=\"kiosk\"]({bb});node[\"highway\"]({bb});way[\"railway\"]({bb});\
         way[\"barrier\"]({bb});node[\"barrier\"=\"bollard\"]({bb});way[\"waterway\"]({bb});\
         nwr[\"leisure\"]({bb});nwr[\"landuse\"]({bb});nwr[\"natural\"][\"natural\"!~\"{BIG_LANDFORMS}\"]({bb});nwr[\"water\"]({bb});\
         nwr[\"man_made\"]({bb});nwr[\"power\"~\"^(pole|tower|transformer)$\"]({bb});nwr[\"advertising\"]({bb});\
         node[\"emergency\"=\"fire_hydrant\"]({bb});nwr[\"place\"=\"square\"]({bb});nwr[\"public_transport\"]({bb});\
         way[\"natural\"=\"coastline\"]({coast});nwr[\"traffic_sign\"]({bb});way[\"area:highway\"]({bb});nwr[\"playground\"]({bb}););(._;>;);out body;"
    )
}

pub fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(UA)
        .build()
        .new_agent()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let body = get_text(agent, url)?;
    if !body.contains("<osm") {
        return Err(format!(
            "unexpected answer: {}",
            body.chars().take(200).collect::<String>()
        ));
    }
    Ok(body)
}

pub fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(200 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    Ok(body)
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What stands between the `<osm>` and `</osm>` of an answer.
fn inner(xml: &str) -> Option<&str> {
    let a = xml.find("<osm")?;
    let a = a + xml[a..].find('>')? + 1;
    let b = xml.rfind("</osm>")?;
    (a <= b).then(|| xml[a..b].trim())
}

/// The main server's map call gives only the ways that touch the area. A palace that reaches
/// past its edge comes with some of its outline missing, the ring does not close, and the
/// whole building is lost (Versailles). Ask for the missing ways of buildings and waters, and
/// for their nodes. `get` fetches a path below the API's root; whatever fails is left as it was.
fn complete(xml: String, get: &dyn Fn(&str) -> Result<String, String>) -> String {
    const MOST_WAYS: usize = 400;
    const MOST_NODES: usize = 6000;
    const AT_ONCE: usize = 400;
    let Ok(map) = fl0wers_core::osm::parse(&xml) else {
        return xml;
    };
    let have: std::collections::BTreeSet<i64> = map.ways.iter().map(|w| w.id).collect();
    let mut want: Vec<(bool, Vec<i64>)> = map
        .relations
        .iter()
        .filter_map(|r| {
            let is = |k: &str, v: &str| r.tags.get(k).is_some_and(|x| x == v);
            let building = r.tags.contains_key("building") || r.tags.contains_key("building:part");
            let water = is("natural", "water") || is("waterway", "riverbank");
            if !(is("type", "multipolygon") || is("type", "building")) || !(building || water) {
                return None;
            }
            let missing: Vec<i64> = r
                .members
                .iter()
                .filter(|m| m.kind == "way" && !have.contains(&m.id))
                .map(|m| m.id)
                .collect();
            // (not all the way up a river)
            let few = if building { 200 } else { 40 };
            (!missing.is_empty() && missing.len() <= few).then_some((water, missing))
        })
        .collect();
    want.sort_by_key(|(water, m)| (*water, m.len())); // buildings first
    let mut ids: Vec<i64> = Vec::new();
    for (_, m) in want {
        if ids.len() + m.len() <= MOST_WAYS {
            ids.extend(m);
        }
    }
    ids.sort_unstable();
    ids.dedup();
    let list = |v: &[i64]| v.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let mut more = String::new();
    let mut nodes: Vec<i64> = Vec::new();
    for part in ids.chunks(AT_ONCE) {
        let Ok(got) = get(&format!("ways?ways={}", list(part))) else {
            continue;
        };
        // (read as text: the parser takes a map with no nodes for an empty one)
        if let Some(x) = inner(&got) {
            nodes.extend(
                x.split("<nd ref=\"")
                    .skip(1)
                    .filter_map(|t| t.split('"').next()?.parse::<i64>().ok()),
            );
            more += x;
            more.push('\n');
        }
    }
    let known = |id: &i64| map.nodes.contains_key(id);
    nodes.retain(|id| !known(id));
    nodes.sort_unstable();
    nodes.dedup();
    if more.is_empty() || nodes.len() > MOST_NODES {
        return xml;
    }
    for part in nodes.chunks(AT_ONCE) {
        // a way with a node missing would be drawn wrong: then rather none of it
        let Some(x) = get(&format!("nodes?nodes={}", list(part)))
            .ok()
            .and_then(|got| Some(inner(&got)?.to_string()))
        else {
            return xml;
        };
        more = x + "\n" + &more;
    }
    let Some(end) = xml.rfind("</osm>") else {
        return xml;
    };
    format!("{}{more}</osm>", &xml[..end])
}

/// Returns the OSM XML and which server it came from ("cache" when reused).
pub fn fetch(lat: f64, lon: f64, r: f64) -> Result<(String, String), String> {
    let b = bbox(lat, lon, r);
    let query = overpass_query(b);
    let dir = cache_dir();
    let cached = dir
        .as_ref()
        .map(|d| d.join(format!("{:016x}.osm", fnv(&query))));
    if let Some(c) = cached.as_ref() {
        let fresh = std::fs::metadata(c)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() < CACHE_DAYS * 86_400);
        if fresh && !FRESH.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(x) = std::fs::read_to_string(c) {
                if x.contains("<osm") {
                    return Ok((x, "cache".into()));
                }
            }
        }
    }
    let mut rec = load_record(dir.as_deref());
    let custom = std::env::var("FL0WERS_OVERPASS").ok();
    let mut servers: Vec<String> = OVERPASS.iter().map(|s| s.to_string()).collect();
    servers.sort_by(|a, b| score(&rec, a).total_cmp(&score(&rec, b)));
    if let Some(c) = custom {
        servers.insert(0, c);
    }
    let q = enc(&query);
    let got = race(&servers, &q, &mut rec);
    save_record(dir.as_deref(), &rec);
    let mut errs = match got {
        Ok((x, from)) => {
            if let Some(c) = cached.as_ref() {
                let _ = std::fs::write(c, &x);
            }
            return Ok((x, from));
        }
        Err(e) => e,
    };
    let api = format!(
        "https://api.openstreetmap.org/api/0.6/map?bbox={:.7},{:.7},{:.7},{:.7}",
        b[1], b[0], b[3], b[2]
    );
    let agent = agent();
    match get(&agent, &api) {
        Ok(x) => {
            let x = complete(x, &|path| {
                get(
                    &agent,
                    &format!("https://api.openstreetmap.org/api/0.6/{path}"),
                )
            });
            if let Some(c) = cached.as_ref() {
                let _ = std::fs::write(c, &x);
            }
            Ok((x, "api.openstreetmap.org".into()))
        }
        Err(e) => {
            errs.push(format!("api.openstreetmap.org: {e}"));
            Err(format!("could not download map data. {}", errs.join("; ")))
        }
    }
}

/// Street objects Mapillary has located from many photos (lamps, benches, signs...) within
/// `r` metres of a point: (lat, lon, object value). Needs a Mapillary access token.
pub fn street_objects(
    lat: f64,
    lon: f64,
    r: f64,
    token: &str,
) -> Result<Vec<([f64; 2], String)>, String> {
    let b = bbox(lat, lon, r);
    let url = format!(
        "https://graph.mapillary.com/map_features?access_token={}&fields=object_value,geometry&bbox={:.6},{:.6},{:.6},{:.6}&limit=5000",
        enc(token.trim()),
        b[1], b[0], b[3], b[2]
    );
    let text = get_text(&agent(), &url).map_err(|e| format!("street photos: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("street photos: {e}"))?;
    let mut out = Vec::new();
    for f in v["data"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let c = &f["geometry"]["coordinates"];
        if let (Some(lo), Some(la), Some(val)) =
            (c[0].as_f64(), c[1].as_f64(), f["object_value"].as_str())
        {
            out.push(([la, lo], val.to_string()));
        }
    }
    Ok(out)
}

/// The Mapillary token from FL0WERS_MAPILLARY_TOKEN, or the file it names in
/// FL0WERS_MAPILLARY_TOKEN_FILE.
pub fn mapillary_token() -> Option<String> {
    if let Ok(t) = std::env::var("FL0WERS_MAPILLARY_TOKEN") {
        if !t.trim().is_empty() {
            return Some(t.trim().to_string());
        }
    }
    let f = std::env::var("FL0WERS_MAPILLARY_TOKEN_FILE")
        .ok()
        .map(std::path::PathBuf::from)
        .or_else(user_token_file)?;
    let t = std::fs::read_to_string(f).ok()?;
    (!t.trim().is_empty()).then(|| t.trim().to_string())
}

/// The per-user place for the token, outside any project so it never ships with a game:
/// %APPDATA%\Fl0wers\mapillary_token.txt on Windows, ~/.config/fl0wers/mapillary_token.txt
/// elsewhere.
pub fn user_token_file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(|a| std::path::PathBuf::from(a).join("Fl0wers"))
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".config").join("fl0wers"))
        })?;
    Some(base.join("mapillary_token.txt"))
}

/// A place name to (lat, lon, full name), from OpenStreetMap's Nominatim search.
pub fn geocode(q: &str) -> Result<(f64, f64, String), String> {
    let url = format!(
        "https://nominatim.openstreetmap.org/search?format=json&limit=1&q={}",
        enc(q)
    );
    // (a busy moment there gives a page instead of an answer: wait a little, ask again)
    let v = answer(3, std::time::Duration::from_secs(2), || {
        get_text(&agent(), &url).map_err(|e| e.to_string())
    })?;
    let hit = v.get(0).ok_or(format!("no place found for '{q}'"))?;
    let num = |k: &str| -> Result<f64, String> {
        hit[k]
            .as_str()
            .and_then(|x| x.parse().ok())
            .ok_or(format!("place search: no {k}"))
    };
    Ok((
        num("lat")?,
        num("lon")?,
        hit["display_name"].as_str().unwrap_or(q).to_string(),
    ))
}

/// What a search says, asked up to `times` times while there is no answer in JSON.
fn answer(
    times: usize,
    pause: std::time::Duration,
    mut ask: impl FnMut() -> Result<String, String>,
) -> Result<serde_json::Value, String> {
    let mut why = String::new();
    for k in 0..times {
        if k > 0 {
            std::thread::sleep(pause);
        }
        match ask() {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(v) => return Ok(v),
                Err(_) => why = "the search site is busy".into(),
            },
            Err(e) => why = e,
        }
    }
    Err(format!(
        "place search failed: {why}. Try again in a minute, or give the place as --at lat,lon"
    ))
}

fn host(url: &str) -> String {
    url.split('/').nth(2).unwrap_or(url).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_search_is_asked_again() {
        let none = std::time::Duration::ZERO;
        let mut n = 0;
        let v = answer(3, none, || {
            n += 1;
            Ok(if n < 3 { "<html>" } else { "[]" }.to_string())
        });
        assert_eq!((v, n), (Ok(serde_json::json!([])), 3));
        let e = answer(2, none, || Ok("<html>".into())).unwrap_err();
        assert!(e.contains("busy") && e.contains("--at"), "{e}");
    }

    #[test]
    fn mirrors_rank_by_record() {
        let mut r = Record::new();
        r.insert("a".into(), (10, 0, 3.0));
        r.insert("b".into(), (2, 8, 3.0));
        r.insert("c".into(), (5, 0, 30.0));
        assert!(score(&r, "a") < score(&r, "unknown"));
        assert!(score(&r, "a") < score(&r, "b"));
        assert!(score(&r, "a") < score(&r, "c"));
    }

    #[test]
    fn bbox_is_about_right() {
        let b = bbox(38.35, 38.32, 250.0);
        assert!(((b[2] - b[0]) * 111_195.0 - 500.0).abs() < 1.0);
        assert!(((b[3] - b[1]) * 111_195.0 * 38.35f64.to_radians().cos() - 500.0).abs() < 1.0);
    }

    #[test]
    fn query_is_url_safe() {
        let q = enc(&overpass_query(bbox(38.35, 38.32, 100.0)));
        assert!(!q.contains(' ') && !q.contains('"') && !q.contains('['));
    }

    #[test]
    fn whole_peninsulas_are_not_asked_for() {
        let q = overpass_query(bbox(41.0473, 29.027, 200.0));
        assert!(
            q.contains(r#"nwr["natural"]["natural"!~"^(peninsula|strait|"#),
            "{q}"
        );
        assert!(!q.contains(r#"nwr["natural"]("#), "{q}");
    }

    #[test]
    fn the_coastline_is_asked_for_from_farther_out() {
        let q = overpass_query(bbox(41.0, 29.0, 200.0));
        let i = q.find(r#"way["natural"="coastline"]("#).expect("asked for");
        let at = &q[i + r#"way["natural"="coastline"]("#.len()..];
        let v: Vec<f64> = at[..at.find(')').unwrap()]
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        let want = bbox(41.0, 29.0, 2200.0);
        for (a, b) in v.iter().zip(want) {
            assert!((a - b).abs() < 1e-5, "{v:?} {want:?}");
        }
    }

    #[test]
    fn a_building_cut_off_at_the_edge_is_completed() {
        let map = r#"<osm version="0.6"><node id="1" lat="48.0" lon="2.0"/>
            <node id="2" lat="48.0" lon="2.001"/>
            <way id="10"><nd ref="1"/><nd ref="2"/></way>
            <relation id="5"><member type="way" ref="10" role="outer"/>
            <member type="way" ref="11" role="outer"/><tag k="type" v="multipolygon"/>
            <tag k="building" v="palace"/></relation>
            <relation id="6"><member type="way" ref="99" role="outer"/>
            <tag k="type" v="multipolygon"/><tag k="landuse" v="forest"/></relation></osm>"#;
        let asked = std::cell::RefCell::new(Vec::new());
        let get = |path: &str| -> Result<String, String> {
            asked.borrow_mut().push(path.to_string());
            Ok(if path.starts_with("ways") {
                r#"<?xml version="1.0"?><osm version="0.6"><way id="11"><nd ref="2"/>
                <nd ref="3"/><nd ref="1"/></way></osm>"#
            } else {
                r#"<osm version="0.6"><node id="3" lat="48.001" lon="2.001"/></osm>"#
            }
            .to_string())
        };
        let full = complete(map.to_string(), &get);
        // only the palace's missing side, and only the node not there yet
        assert_eq!(*asked.borrow(), ["ways?ways=11", "nodes?nodes=3"]);
        let m = fl0wers_core::osm::parse(&full).unwrap();
        assert_eq!((m.ways.len(), m.nodes.len(), m.relations.len()), (2, 3, 2));
        let (_, st) = fl0wers_core::build_from_osm(&full, &Default::default()).unwrap();
        assert_eq!(st.buildings, 1);
        // no answer: the map as it was
        let none = complete(map.to_string(), &|_| Err("down".into()));
        assert_eq!(none, map);
    }

    /// Against the real server: `cargo test -p fl0wers-mcp -- --ignored versailles`
    #[test]
    #[ignore = "needs the network"]
    fn versailles_has_its_palace() {
        let agent = agent();
        let ask = |path: &str| {
            get(
                &agent,
                &format!("https://api.openstreetmap.org/api/0.6/{path}"),
            )
        };
        let b = bbox(48.8049, 2.1204, 200.0);
        let map = ask(&format!("map?bbox={},{},{},{}", b[1], b[0], b[3], b[2])).unwrap();
        let full = complete(map.clone(), &ask);
        if let Ok(to) = std::env::var("FL0WERS_LIVE_OUT") {
            std::fs::write(to, &full).unwrap();
        }
        let parts = |xml: &str| {
            fl0wers_core::build_from_osm(xml, &Default::default())
                .unwrap()
                .1
                .skipped_buildings
        };
        assert!(parts(&full) < parts(&map));
    }
}
