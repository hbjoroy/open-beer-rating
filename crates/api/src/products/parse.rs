use open_tappd_domain::codes::{ProductHint, Source, gtin};
use serde_json::Value;

fn title(value: &Value) -> Option<String> {
    let s = value
        .as_str()?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!s.is_empty() && s.len() <= 200 && !s.contains("://") && !s.chars().any(char::is_control))
        .then_some(s)
}

fn strength(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().replace(',', ".").parse().ok())
        .filter(|n| (0.0..=100.0).contains(n))
}

fn packaging(word: &str) -> bool {
    let lower = word.to_lowercase();
    let w = lower.trim_matches([',', '(', ')']);
    if matches!(
        w,
        "boks" | "flaske" | "bottle" | "can" | "ml" | "cl" | "l" | "liter" | "litre"
    ) {
        return true;
    }
    let rest =
        w.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, ',' | '.' | 'x' | '×'));
    rest.len() < w.len()
        && (matches!(rest, "ml" | "cl" | "l" | "pk" | "pack")
            || (rest.is_empty() && (w.starts_with("0,") || w.starts_with("0."))))
}

fn make_hint(
    source: Source,
    name: String,
    brand: Option<String>,
    abv: Option<f64>,
) -> Option<ProductHint> {
    let mut abv = abv;
    let mut words = Vec::new();
    for word in name.split_whitespace() {
        let token = word.trim_matches([',', '(', ')']);
        if let Some(number) = token.strip_suffix('%')
            && let Some(n) = strength(&Value::String(number.into()))
        {
            if abv.is_some_and(|value| (n - value).abs() > 0.05) {
                return None;
            }
            abv = Some(n);
            continue;
        }
        if !packaging(word) {
            words.push(word);
        }
    }
    if words.len() > 1
        && brand.as_deref().is_some_and(|brand| {
            words
                .last()
                .is_some_and(|word| word.eq_ignore_ascii_case(brand))
        })
    {
        words.pop();
    }
    let name = words.join(" ").trim_matches([',', ' ']).to_string();
    let tokens = name.to_lowercase();
    let style = tokens.split_whitespace().find_map(|word| match word {
        "ipa" if !tokens.contains("session ipa") => Some("IPA"),
        "pilsner" => Some("Pilsner"),
        "lager" => Some("Lager"),
        "stout" => Some("Stout"),
        "porter" => Some("Porter"),
        "pils" => Some("Pils"),
        "weissbier" => Some("Weissbier"),
        "pale" if tokens.contains("pale ale") => Some("Pale Ale"),
        "ipa" if tokens.contains("session ipa") => Some("Session IPA"),
        _ => None,
    });
    if name.is_empty() {
        return None;
    }
    Some(ProductHint {
        source,
        name,
        brand,
        abv,
        style: style.map(String::from),
    })
}

fn looks_like_beer(hint: &ProductHint) -> bool {
    hint.style.is_some()
        || hint
            .name
            .to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|word| {
                word.ends_with("øl")
                    || matches!(
                        word,
                        "beer" | "bier" | "ale" | "saison" | "weizen" | "neipa" | "dipa" | "ipa"
                    )
            })
}

fn beer_category(product: &Value) -> bool {
    product["category"].as_array().is_some_and(|categories| {
        categories.iter().any(|category| {
            category["name"].as_str().is_some_and(|s| {
                let name = s.trim().to_lowercase();
                name.ends_with("øl") || name.starts_with("øl ") || name == "beer"
            })
        })
    })
}

pub(super) fn hints(source: Source, code: &str, body: &[u8]) -> Result<Vec<ProductHint>, ()> {
    let json: Value = serde_json::from_slice(body).map_err(|_| ())?;
    let mut hints = Vec::new();
    match source {
        Source::OpenFoodFacts => {
            let p = &json["product"];
            if json["status"] == "failure" {
                return Ok(hints);
            }
            if !p.is_object() || gtin(json["code"].as_str().ok_or(())?).as_deref() != Some(code) {
                return Err(());
            }
            let Some(name) = title(&p["product_name_no"]).or_else(|| title(&p["product_name"]))
            else {
                return Ok(hints);
            };
            let abv = strength(&p["nutriments"]["alcohol"])
                .or_else(|| strength(&p["nutriments"]["alcohol_100g"]));
            let beer = p["categories_tags"].as_array().is_some_and(|tags| {
                tags.iter().any(|t| {
                    t.as_str()
                        .is_some_and(|s| s == "en:beers" || s.ends_with("-beers"))
                })
            });
            if let Some(hint) = make_hint(source, name, title(&p["brands"]), abv)
                && (beer || looks_like_beer(&hint))
            {
                hints.push(hint);
            }
        }
        Source::Kassalapp => {
            let data = &json["data"];
            if gtin(data["ean"].as_str().ok_or(())?).as_deref() != Some(code) {
                return Err(());
            }
            for p in data["products"].as_array().ok_or(())?.iter().take(32) {
                let Some(name) = title(&p["name"]) else {
                    continue;
                };
                let brand = title(&p["brand"]).or_else(|| title(&p["vendor"]));
                if let Some(hint) = make_hint(source, name, brand, None)
                    && (beer_category(p) || looks_like_beer(&hint))
                    && !hints.iter().any(|other| {
                        other.name.to_lowercase() == hint.name.to_lowercase()
                            && other.brand.as_ref().map(|s| s.to_lowercase())
                                == hint.brand.as_ref().map(|s| s.to_lowercase())
                            && other.abv == hint.abv
                    })
                {
                    hints.push(hint);
                    if hints.len() == 3 {
                        break;
                    }
                }
            }
        }
        Source::Manual => return Err(()),
    }
    Ok(hints)
}
