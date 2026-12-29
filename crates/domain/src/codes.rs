#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    Beer(uuid::Uuid),
    Untappd(i64),
    Gtin(String),
}

/// A product hint is never itself a catalog identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Manual,
    OpenFoodFacts,
    Kassalapp,
}

impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::OpenFoodFacts => "open_food_facts",
            Self::Kassalapp => "kassalapp",
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ProductHint {
    pub source: Source,
    pub name: String,
    pub brand: Option<String>,
    pub abv: Option<f64>,
    pub style: Option<String>,
}

/// One representation for equivalent UPC-A, EAN and zero-padded GTIN codes.
pub fn gtin(input: &str) -> Option<String> {
    let digits = compact(input);
    if !matches!(digits.len(), 8 | 12 | 13 | 14)
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || digits.bytes().all(|b| b == b'0')
    {
        return None;
    }
    let sum: u32 = digits
        .bytes()
        .rev()
        .zip([1, 3].into_iter().cycle())
        .map(|(b, weight)| u32::from(b - b'0') * weight)
        .sum();
    sum.is_multiple_of(10).then(|| format!("{digits:0>14}"))
}

/// Render a validated GTIN-14 in the usual EAN-8 or EAN-13 notation where possible.
pub fn retail_code(code: &str) -> &str {
    if code.len() != 14 {
        return code;
    }
    code.strip_prefix("000000")
        .or_else(|| code.strip_prefix('0'))
        .unwrap_or(code)
}

pub fn invitation(input: &str) -> Option<String> {
    let code = compact(input);
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| code.to_ascii_uppercase())
}

fn compact(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_package_identifiers_and_rejects_typos() {
        for value in [
            "036000291452",
            "0036000291452",
            "00036000291452",
            "0 36000-29145 2",
        ] {
            assert_eq!(gtin(value).as_deref(), Some("00036000291452"));
        }
        assert_eq!(gtin("96385074").as_deref(), Some("00000096385074"));
        for bad in [
            "",
            "00000000",
            "123456",
            "036000291453",
            "9638507x",
            "40063813339311",
        ] {
            assert_eq!(gtin(bad), None);
        }
    }
    #[test]
    fn codes_accept_paste_without_truncation() {
        assert_eq!(invitation(" fj7-k9t\n").as_deref(), Some("FJ7K9T"));
        assert_eq!(invitation("FJ7K9TX"), None);
        assert_eq!(invitation("FJ7/9T"), None);
    }
}
