// SPDX-License-Identifier: MIT OR Apache-2.0
//! What Wikidata says about statues (CC0): what kind of statue it is (equestrian, bust,
//! seated...), its height and its material. Kept in a cache folder, one file per item.

use fl0wers_core::statue::WikidataFacts;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const API: &str = "https://www.wikidata.org/w/api.php";

fn valid(id: &str) -> bool {
    id.len() > 1 && id.starts_with('Q') && id[1..].bytes().all(|b| b.is_ascii_digit())
}

/// The item ids a claim points to.
fn targets(claims: &Value, prop: &str) -> Vec<String> {
    claims[prop]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            c["mainsnak"]["datavalue"]["value"]["id"]
                .as_str()
                .map(String::from)
        })
        .collect()
}

/// Height in metres from P2048 (metres or centimetres).
fn height(claims: &Value) -> Option<f64> {
    claims["P2048"].as_array()?.iter().find_map(|c| {
        let v = &c["mainsnak"]["datavalue"]["value"];
        let amount: f64 = v["amount"].as_str()?.trim_start_matches('+').parse().ok()?;
        let unit = v["unit"].as_str().unwrap_or("");
        if unit.ends_with("/Q11573") {
            Some(amount)
        } else if unit.ends_with("/Q174728") {
            Some(amount / 100.0)
        } else {
            None
        }
    })
}

/// Facts from the entity JSON (claims) and English labels of the items they point to.
pub fn facts_from(entity: &Value, labels: &HashMap<String, String>) -> WikidataFacts {
    let claims = &entity["claims"];
    let name = |ids: Vec<String>| -> Vec<String> {
        ids.iter().filter_map(|i| labels.get(i).cloned()).collect()
    };
    WikidataFacts {
        kinds: name(targets(claims, "P31")),
        height: height(claims),
        materials: name(targets(claims, "P186")),
    }
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value, String> {
    let body = crate::osmfetch::get_text(agent, url)?;
    serde_json::from_str(&body).map_err(|e| format!("Wikidata: {e}"))
}

/// Facts for the given items, from the cache or Wikidata (50 at a time).
pub fn facts_for(ids: &[String], cache: &Path) -> Result<HashMap<String, WikidataFacts>, String> {
    let _ = std::fs::create_dir_all(cache);
    let ids: Vec<String> = ids.iter().filter(|i| valid(i)).cloned().collect();
    let agent = crate::osmfetch::agent();
    let mut entities: HashMap<String, Value> = HashMap::new();
    let mut missing = Vec::new();
    for id in &ids {
        match std::fs::read_to_string(cache.join(format!("{id}.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            Some(v) => {
                entities.insert(id.clone(), v);
            }
            None => missing.push(id.clone()),
        }
    }
    for chunk in missing.chunks(50) {
        let url = format!(
            "{API}?action=wbgetentities&format=json&props=claims&ids={}",
            chunk.join("%7C")
        );
        let v = get_json(&agent, &url)?;
        for id in chunk {
            let e = v["entities"][id].clone();
            if e.is_object() {
                // keep only what is used, so the cache stays small
                let small = serde_json::json!({"claims": {
                    "P31": e["claims"]["P31"], "P186": e["claims"]["P186"], "P2048": e["claims"]["P2048"]
                }});
                let _ = std::fs::write(cache.join(format!("{id}.json")), small.to_string());
                entities.insert(id.clone(), small);
            }
        }
    }
    // English labels of the kinds and materials
    let mut want: Vec<String> = entities
        .values()
        .flat_map(|e| {
            let mut t = targets(&e["claims"], "P31");
            t.extend(targets(&e["claims"], "P186"));
            t
        })
        .collect();
    want.sort();
    want.dedup();
    let label_file = cache.join("labels.json");
    let mut labels: HashMap<String, String> = std::fs::read_to_string(&label_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let need: Vec<String> = want
        .into_iter()
        .filter(|i| !labels.contains_key(i))
        .collect();
    for chunk in need.chunks(50) {
        let url = format!(
            "{API}?action=wbgetentities&format=json&props=labels&languages=en&ids={}",
            chunk.join("%7C")
        );
        let v = get_json(&agent, &url)?;
        for id in chunk {
            if let Some(l) = v["entities"][id]["labels"]["en"]["value"].as_str() {
                labels.insert(id.clone(), l.to_string());
            }
        }
    }
    if let Ok(t) = serde_json::to_string(&labels) {
        let _ = std::fs::write(&label_file, t);
    }
    Ok(ids
        .iter()
        .filter_map(|id| {
            entities
                .get(id)
                .map(|e| (id.clone(), facts_from(e, &labels)))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_kind_height_and_material() {
        let e = serde_json::json!({"claims": {
            "P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q2620052"}}}}],
            "P186": [{"mainsnak": {"datavalue": {"value": {"id": "Q34095"}}}}],
            "P2048": [{"mainsnak": {"datavalue": {"value": {"amount": "+450", "unit": "http://www.wikidata.org/entity/Q174728"}}}}]
        }});
        let labels: HashMap<String, String> = [
            ("Q2620052".to_string(), "equestrian statue".to_string()),
            ("Q34095".to_string(), "bronze".to_string()),
        ]
        .into_iter()
        .collect();
        let f = facts_from(&e, &labels);
        assert_eq!(f.kinds, vec!["equestrian statue"]);
        assert_eq!(f.materials, vec!["bronze"]);
        assert_eq!(f.height, Some(4.5));
        assert!(valid("Q42") && !valid("Q") && !valid("P31") && !valid("Q4|2"));
    }
}
