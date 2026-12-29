use axum::Json;
use axum::extract::{Path, Query, State};
use open_tappd_domain::codes::{Product, ProductHint, Source};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::jwt::AuthUser;
use crate::db;
use crate::errors::ApiError;
use crate::state::AppState;
use open_tappd_domain::validation;

#[derive(Debug, Deserialize)]
pub struct CreateBeerRequest {
    pub brewery_id: Uuid,
    pub name: String,
    pub style: Option<String>,
    pub abv: Option<f64>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BeerResponse {
    pub id: Uuid,
    pub brewery_id: Uuid,
    pub brewery_name: String,
    pub name: String,
    pub style: Option<String>,
    pub abv: Option<f64>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BeerDetailResponse {
    pub id: Uuid,
    pub brewery_id: Uuid,
    pub brewery_name: String,
    pub name: String,
    pub style: Option<String>,
    pub abv: Option<f64>,
    pub description: Option<String>,
    pub average_score: Option<f64>,
    pub rating_count: i64,
    pub total_tastings: i64,
    pub brewery_city: Option<String>,
    pub brewery_country: Option<String>,
    pub product_sources: Vec<Source>,
}

#[derive(Debug, Deserialize)]
pub struct BeerListParams {
    pub brewery_id: Option<Uuid>,
    pub style: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn create_beer(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<CreateBeerRequest>,
) -> Result<(axum::http::StatusCode, Json<BeerResponse>), ApiError> {
    if req.name.is_empty() || req.name.len() > 200 {
        return Err(ApiError::Validation(
            "Beer name must be 1-200 characters".into(),
        ));
    }
    if let Some(abv) = req.abv {
        validation::validate_abv(abv)?;
    }

    // Verify brewery exists
    db::breweries::get_brewery(&state.pool, req.brewery_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Brewery not found".into()))?;

    let beer = db::beers::create_beer(
        &state.pool,
        req.brewery_id,
        &req.name,
        req.style.as_deref(),
        req.abv,
        req.description.as_deref(),
    )
    .await?;

    Ok((
        axum::http::StatusCode::CREATED,
        Json(BeerResponse::from(beer)),
    ))
}

pub async fn list_beers(
    State(state): State<AppState>,
    Query(params): Query<BeerListParams>,
) -> Result<Json<Vec<BeerResponse>>, ApiError> {
    let limit = params.limit.unwrap_or(20).clamp(1, 100);
    let offset = params.offset.unwrap_or(0).max(0);
    if params
        .search
        .as_ref()
        .is_some_and(|q| q.chars().count() > 200)
    {
        return Err(ApiError::Validation(
            "Search is limited to 200 characters".into(),
        ));
    }

    let beers = db::beers::list_beers(
        &state.pool,
        params.brewery_id,
        params.style.as_deref(),
        params.search.as_deref(),
        limit,
        offset,
    )
    .await?;

    Ok(Json(beers.into_iter().map(BeerResponse::from).collect()))
}

pub async fn get_beer(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<BeerDetailResponse>, ApiError> {
    let beer = db::beers::get_beer(&state.pool, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Beer not found".into()))?;

    let aggregate = db::ratings::get_beer_aggregate(&state.pool, id).await?;

    Ok(Json(BeerDetailResponse {
        id: beer.id,
        brewery_id: beer.brewery_id,
        brewery_name: beer.brewery_name,
        name: beer.name,
        style: beer.style,
        abv: beer.abv,
        description: beer.description,
        average_score: aggregate.average_score,
        rating_count: aggregate.rating_count.unwrap_or(0),
        total_tastings: db::tastings::count_beer_tastings(&state.pool, id).await?,
        brewery_city: beer.brewery_city,
        brewery_country: beer.brewery_country,
        product_sources: db::beers::product_sources(&state.pool, id).await?,
    }))
}

fn validated_gtin(raw: &str) -> Result<String, ApiError> {
    open_tappd_domain::codes::gtin(raw)
        .ok_or_else(|| ApiError::Validation("Ugyldig strekkode".into()))
}

pub async fn lookup_product(
    State(state): State<AppState>,
    Json(product): Json<Product>,
) -> Result<Json<Option<BeerResponse>>, ApiError> {
    let id = match product {
        Product::Beer(id) => Some(id),
        Product::Gtin(code) => db::beers::by_gtin(&state.pool, &validated_gtin(&code)?).await?,
        Product::Untappd(id) if id > 0 => db::beers::by_untappd_id(&state.pool, id).await?,
        Product::Untappd(_) => return Err(ApiError::Validation("Ugyldig øl-ID".into())),
    };
    let Some(id) = id else { return Ok(Json(None)) };
    Ok(Json(
        db::beers::get_beer(&state.pool, id)
            .await?
            .map(BeerResponse::from),
    ))
}

#[derive(Deserialize)]
pub struct LinkProduct {
    gtin: String,
    #[serde(default)]
    source: Source,
}

pub async fn link_product(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<LinkProduct>,
) -> Result<axum::http::StatusCode, ApiError> {
    let gtin = validated_gtin(&req.gtin)?;
    db::beers::get_beer(&state.pool, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Fann ikkje ølet".into()))?;
    if !db::beers::link_product(&state.pool, id, &gtin, origin(&state, &gtin, req.source)).await? {
        return Err(ApiError::Conflict(
            "Strekkoden er allereie knytt til eit anna øl.".into(),
        ));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

impl From<db::beers::BeerRow> for BeerResponse {
    fn from(beer: db::beers::BeerRow) -> Self {
        Self {
            id: beer.id,
            brewery_id: beer.brewery_id,
            brewery_name: beer.brewery_name,
            name: beer.name,
            style: beer.style,
            abv: beer.abv,
            description: beer.description,
        }
    }
}

#[derive(Serialize)]
struct Discovery {
    known: Option<BeerResponse>,
    hints: Vec<ProductHint>,
    candidates: Vec<BeerResponse>,
    unavailable: bool,
}

fn origin(state: &AppState, code: &str, requested: Source) -> Source {
    if let Some(sources) = &state.products
        && sources.has_hint(code, requested)
    {
        requested
    } else {
        Source::Manual
    }
}

/// Authenticated scans may consult providers. The public local lookup stays
/// backward compatible, never consumes a quota or shares a scanned code.
pub async fn discover_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<LinkProduct>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let code = validated_gtin(&req.gtin)?;
    let mut result = Discovery {
        known: None,
        hints: vec![],
        candidates: vec![],
        unavailable: false,
    };
    if let Some(id) = db::beers::by_gtin(&state.pool, &code).await? {
        result.known = db::beers::get_beer(&state.pool, id)
            .await?
            .map(BeerResponse::from);
    } else if let Some(sources) = &state.products {
        let suggestions = sources.suggest(&code, auth.user_id).await;
        result.unavailable = suggestions.unavailable;
        result.hints = suggestions.hints;
        for hint in &result.hints {
            for row in db::beers::candidates(&state.pool, hint).await? {
                if !result.candidates.iter().any(|b| b.id == row.id) {
                    result.candidates.push(row.into());
                }
            }
        }
    }
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(result),
    ))
}

#[derive(Deserialize)]
pub struct NewProduct {
    gtin: String,
    source: Source,
    name: String,
    brewery: String,
    style: Option<String>,
    abv: Option<f64>,
}

pub async fn create_product(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<NewProduct>,
) -> Result<(axum::http::StatusCode, Json<BeerResponse>), ApiError> {
    let code = validated_gtin(&req.gtin)?;
    let name = req.name.trim();
    let brewery = req.brewery.trim();
    let style = req
        .style
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if [name, brewery]
        .iter()
        .any(|s| s.is_empty() || s.len() > 200)
        || style.is_some_and(|s| s.len() > 100)
    {
        return Err(ApiError::Validation(
            "Sjekk ølnamn, bryggeri og stil.".into(),
        ));
    }
    if let Some(abv) = req.abv {
        validation::validate_abv(abv)?;
    }
    let source = origin(&state, &code, req.source);
    let row = db::beers::create_product(&state.pool, &code, source, name, brewery, style, req.abv)
        .await?;
    Ok((axum::http::StatusCode::CREATED, Json(row.into())))
}
