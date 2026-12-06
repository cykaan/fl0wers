//! Download OpenStreetMap data around a point.
//!
//! Overpass (made for reading map data) is tried first, with only what Fl0wers uses:
//! buildings and building parts, roads and paths, trees, places of worship, and the
//! historic objects, heritage sites and museums that tell a historic quarter. If no
//! Overpass server answers, the main OSM API (everything in the box, small areas only)
//! is the fallback. Set FL0WERS_OVERPASS to use another Overpass server.

use std::time::Duration;

const UA: &str = concat!(
    "fl0wers-mcp/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/cykaan/fl0wers)"
);
const OVERPASS: [&str; 2] = [
    "https://overpass-api.de/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
];

/// Bounding box (south, west, north, east) of a circle of `r` metres.
pub fn bbox(lat: f64, lon: f64, r: f64) -> [f64; 4] {
    let dlat = r / 111_195.0;
    let dlon = dlat / lat.to_radians().cos().max(0.01);
    [lat - dlat, lon - dlon, lat + dlat, lon + dlon]
}

pub fn overpass_query(b: [f64; 4]) -> String {
    let bb = format!("{:.7},{:.7},{:.7},{:.7}", b[0], b[1], b[2], b[3]);
    format!(
        "[out:xml][timeout:90];(way[\"building\"]({bb});way[\"building:part\"]({bb});relation[\"building\"]({bb});\
         relation[\"type\"=\"multipolygon\"][\"building\"]({bb});way[\"highway\"]({bb});node[\"natural\"=\"tree\"]({bb});\
         nwr[\"historic\"]({bb});nwr[\"heritage\"]({bb});nwr[\"tourism\"~\"^(museum|attraction)$\"]({bb});\
         nwr[\"amenity\"]({bb});nwr[\"shop\"=\"kiosk\"]({bb});node[\"highway\"]({bb});way[\"railway\"]({bb});\
         way[\"barrier\"]({bb});node[\"barrier\"=\"bollard\"]({bb});way[\"waterway\"]({bb});\
         nwr[\"leisure\"]({bb});nwr[\"landuse\"]({bb});nwr[\"natural\"]({bb});nwr[\"water\"]({bb});\
         nwr[\"man_made\"]({bb});nwr[\"power\"~\"^(pole|tower|transformer)$\"]({bb});nwr[\"advertising\"]({bb});\
         node[\"emergency\"=\"fire_hydrant\"]({bb});nwr[\"place\"=\"square\"]({bb});nwr[\"public_transport\"]({bb});\
         nwr[\"traffic_sign\"]({bb});way[\"area:highway\"]({bb});nwr[\"playground\"]({bb}););(._;>;);out body;"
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

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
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

/// Returns the OSM XML and which server it came from.
pub fn fetch(lat: f64, lon: f64, r: f64) -> Result<(String, String), String> {
    let b = bbox(lat, lon, r);
    let ag = agent();
    let mut errs = Vec::new();
    let custom = std::env::var("FL0WERS_OVERPASS").ok();
    let servers: Vec<&str> = custom.as_deref().into_iter().chain(OVERPASS).collect();
    let q = enc(&overpass_query(b));
    for s in servers {
        match get(&ag, &format!("{s}?data={q}")) {
            Ok(x) => return Ok((x, host(s))),
            Err(e) => errs.push(format!("{}: {e}", host(s))),
        }
    }
    let api = format!(
        "https://api.openstreetmap.org/api/0.6/map?bbox={:.7},{:.7},{:.7},{:.7}",
        b[1], b[0], b[3], b[2]
    );
    match get(&ag, &api) {
        Ok(x) => Ok((x, "api.openstreetmap.org".into())),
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
    let text = get_text(&agent(), &url).map_err(|e| format!("place search failed: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("place search: {e}"))?;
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

fn host(url: &str) -> String {
    url.split('/').nth(2).unwrap_or(url).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
