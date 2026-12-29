use super::*;
use axum::{Router, extract::OriginalUri, http::HeaderMap, routing::get};
use serde_json::json;
use std::sync::Arc;

const CODE: &str = "07030019532011";
const OFF: &str = r#"{"status":"success","code":"7030019532011","product":{"product_name":"Hansa pilsner, 4,7%","brands":"Hansa borg as","nutriments":{"alcohol":4.7},"categories_tags":["en:beers"]}}"#;
const KASSAL: &str = r#"{"data":{"ean":"7030019532011","products":[{"name":"Hansa Pilsner 0,5l boks","brand":"Hansa"},{"name":"HANSA PILSNER 0,50","brand":"Hansa"},{"name":"Hansa Pilsner Lite 0,5l","brand":"Hansa"}]}}"#;

#[test]
fn verified_codes_and_fields_only() {
    let off = parse::hints(Source::OpenFoodFacts, CODE, OFF.as_bytes()).unwrap();
    assert_eq!(off[0].name, "Hansa pilsner");
    assert_eq!(off[0].abv, Some(4.7));
    let kassal = parse::hints(Source::Kassalapp, CODE, KASSAL.as_bytes()).unwrap();
    assert_eq!(kassal.len(), 2);
    assert_eq!(kassal[0].name, "Hansa Pilsner");
    assert_eq!(kassal[1].name, "Hansa Pilsner Lite");
    for (provider, body) in [(Source::OpenFoodFacts, OFF), (Source::Kassalapp, KASSAL)] {
        assert!(parse::hints(provider, "07072712010991", body.as_bytes()).is_err());
        assert!(parse::hints(provider, CODE, b"bad JSON").is_err());
    }
    let non_beer =
        json!({"code":CODE,"product":{"product_name":"Pizza","categories_tags":["en:pizzas"]}});
    assert!(
        parse::hints(
            Source::OpenFoodFacts,
            CODE,
            &serde_json::to_vec(&non_beer).unwrap()
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn unrelated_groceries_are_not_beer_suggestions() {
    let items = json!({"data":{"ean":"7030019532011","products":[
        {"name":"Frosen pizza","category":[{"name":"Frys"}]},
        {"name":"Kjølebag","category":[{"name":"Mat"}]},
        {"name":"Nordlys 330ml", "category":[{"name":"Drikke"},{"name":"Øl"}]},
        {"name":"Sommarøl 4,5% 0,33l"}
    ]}});
    let found = parse::hints(
        Source::Kassalapp,
        CODE,
        &serde_json::to_vec(&items).unwrap(),
    )
    .unwrap();
    assert_eq!(
        found
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        ["Nordlys", "Sommarøl"]
    );
    assert_eq!(found[1].abv, Some(4.5));
    let inconsistent = OFF.replace("4,7%", "7,5%");
    assert!(
        parse::hints(Source::OpenFoodFacts, CODE, inconsistent.as_bytes())
            .unwrap()
            .is_empty()
    );
}

type Requests = Arc<Mutex<Vec<(String, bool)>>>;
async fn serve(
    off: (StatusCode, &'static str),
    kassal: (StatusCode, &'static str),
    enabled: bool,
) -> (Sources, Requests) {
    let seen = Requests::default();
    let log = seen.clone();
    let router = Router::new().fallback(get(
        move |OriginalUri(uri): OriginalUri, headers: HeaderMap| {
            let log = log.clone();
            async move {
                let authorized = headers
                    .get("authorization")
                    .is_some_and(|h| h == "Bearer test-key");
                log.lock().unwrap().push((uri.path().into(), authorized));
                assert!(
                    headers["user-agent"]
                        .to_str()
                        .unwrap()
                        .starts_with("OpenDrinks/")
                );
                if uri.path().starts_with("/off/") {
                    assert!(!headers.contains_key("authorization"));
                    off
                } else {
                    assert!(authorized);
                    kassal
                }
            }
        },
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let sources = Sources::new(
        Some(&format!("{base}/off")),
        false,
        &format!("{base}/kassal"),
        enabled.then_some("test-key"),
    )
    .unwrap();
    (sources, seen)
}

#[tokio::test]
async fn positive_cache_prevents_fanout_across_users() {
    let (sources, seen) = serve((StatusCode::OK, OFF), (StatusCode::OK, KASSAL), true).await;
    let (one, two) = tokio::join!(
        sources.suggest(CODE, Uuid::new_v4()),
        sources.suggest(CODE, Uuid::new_v4())
    );
    assert_eq!(one.hints[0].source, Source::OpenFoodFacts);
    assert_eq!(two.hints, one.hints);
    assert_eq!(
        *seen.lock().unwrap(),
        [("/off/7030019532011".into(), false)]
    );
}

#[tokio::test]
async fn fallback_on_miss_outage_or_malformed_data_keeps_key_private() {
    for off in [
        (StatusCode::NOT_FOUND, ""),
        (StatusCode::SERVICE_UNAVAILABLE, ""),
        (StatusCode::OK, "broken"),
        (StatusCode::TOO_MANY_REQUESTS, ""),
    ] {
        let (sources, seen) = serve(off, (StatusCode::OK, KASSAL), true).await;
        let result = sources.suggest(CODE, Uuid::new_v4()).await;
        assert!(!result.unavailable);
        assert_eq!(result.hints[0].source, Source::Kassalapp);
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("/off/7030019532011".into(), false),
                ("/kassal/7030019532011".into(), true)
            ]
        );
    }
}

#[tokio::test]
async fn missing_key_negative_cache_and_transient_failure_are_distinct() {
    let missing = (StatusCode::NOT_FOUND, "");
    let (sources, seen) = serve(missing, (StatusCode::OK, KASSAL), false).await;
    for _ in 0..2 {
        let result = sources.suggest(CODE, Uuid::new_v4()).await;
        assert!(result.hints.is_empty() && !result.unavailable);
    }
    assert_eq!(seen.lock().unwrap().len(), 1);
    let (sources, seen) = serve(
        (StatusCode::BAD_GATEWAY, ""),
        (StatusCode::UNAUTHORIZED, ""),
        true,
    )
    .await;
    for _ in 0..2 {
        assert!(sources.suggest(CODE, Uuid::new_v4()).await.unavailable);
    }
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[test]
fn sliding_limits_reset_and_cooldowns_are_respected() {
    let mut budget = Budget::default();
    let now = Instant::now();
    for _ in 0..15 {
        assert!(budget.allow(now, 15));
    }
    assert!(!budget.allow(now, 15));
    assert!(budget.allow(now + MINUTE, 15));
    budget.cooldown = Some(now + MINUTE * 3);
    assert!(!budget.allow(now + MINUTE * 2, 15));
}

#[tokio::test]
async fn unpads_ean8_and_keeps_gtin14_on_provider_requests() {
    let missing = (StatusCode::NOT_FOUND, "");
    let (sources, seen) = serve(missing, missing, true).await;
    for code in ["00000096385074", "10012345000017"] {
        let result = sources.suggest(code, Uuid::new_v4()).await;
        assert!(result.hints.is_empty() && !result.unavailable);
    }
    assert_eq!(
        *seen.lock().unwrap(),
        [
            ("/off/96385074".into(), false),
            ("/kassal/96385074".into(), true),
            ("/off/10012345000017".into(), false),
            ("/kassal/10012345000017".into(), true)
        ]
    );
}
