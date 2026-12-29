use crate::errors::ApiError;
use chrono::{DateTime, Utc};
use open_tappd_domain::codes::{ProductHint, Source};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct BeerRow {
    pub id: Uuid,
    pub brewery_id: Uuid,
    pub brewery_name: String,
    pub brewery_city: Option<String>,
    pub brewery_country: Option<String>,
    pub name: String,
    pub style: Option<String>,
    pub abv: Option<f64>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn create_beer(
    pool: &PgPool,
    brewery_id: Uuid,
    name: &str,
    style: Option<&str>,
    abv: Option<f64>,
    description: Option<&str>,
) -> Result<BeerRow, sqlx::Error> {
    sqlx::query_as::<_, BeerRow>(
        r#"
        WITH inserted AS (
            INSERT INTO beers (brewery_id, name, style, abv, description)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING *
        )
        SELECT b.*, br.name AS brewery_name, br.city AS brewery_city, br.country AS brewery_country
        FROM inserted b JOIN breweries br ON br.id = b.brewery_id
        "#,
    )
    .bind(brewery_id)
    .bind(name)
    .bind(style)
    .bind(abv)
    .bind(description)
    .fetch_one(pool)
    .await
}

pub async fn list_beers(
    pool: &PgPool,
    brewery_id: Option<Uuid>,
    style: Option<&str>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<BeerRow>, sqlx::Error> {
    sqlx::query_as::<_, BeerRow>(
        r#"
        SELECT b.id, b.brewery_id, br.name AS brewery_name, br.city AS brewery_city,
               br.country AS brewery_country, b.name, b.style, b.abv, b.description, b.created_at
        FROM beers b JOIN breweries br ON br.id = b.brewery_id
        WHERE ($1::uuid IS NULL OR b.brewery_id = $1)
          AND ($2::text IS NULL OR b.style ILIKE $2)
          AND NOT EXISTS (
              SELECT FROM unnest($3::text[]) AS terms(term)
              WHERE strpos(lower(concat_ws(' ', b.name, br.name, b.style)), lower(term)) = 0
          )
        ORDER BY b.name, b.id
        LIMIT $4 OFFSET $5
        "#,
    )
    .bind(brewery_id)
    .bind(style)
    .bind(
        search
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>(),
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

pub async fn get_beer(pool: &PgPool, id: Uuid) -> Result<Option<BeerRow>, sqlx::Error> {
    sqlx::query_as::<_, BeerRow>(
        "SELECT b.id, b.brewery_id, br.name AS brewery_name, br.city AS brewery_city,
               br.country AS brewery_country, b.name, b.style, b.abv, b.description, b.created_at
         FROM beers b JOIN breweries br ON br.id = b.brewery_id WHERE b.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn by_gtin(pool: &PgPool, gtin: &str) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT beer_id FROM beer_gtins WHERE gtin=$1")
        .bind(gtin)
        .fetch_optional(pool)
        .await
}

pub async fn product_sources(pool: &PgPool, beer: Uuid) -> Result<Vec<Source>, sqlx::Error> {
    let names = sqlx::query_scalar::<_,String>(
        "SELECT DISTINCT source FROM beer_gtins WHERE beer_id=$1 AND source <> 'manual' ORDER BY source"
    ).bind(beer).fetch_all(pool).await?;
    Ok(names
        .iter()
        .filter_map(|s| match s.as_str() {
            "open_food_facts" => Some(Source::OpenFoodFacts),
            "kassalapp" => Some(Source::Kassalapp),
            _ => None,
        })
        .collect())
}

pub async fn by_untappd_id(pool: &PgPool, id: i64) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM beers WHERE untappd_id=$1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn link_product(
    pool: &PgPool,
    beer: Uuid,
    gtin: &str,
    source: Source,
) -> Result<bool, sqlx::Error> {
    // A second contributor can confirm a mapping, but cannot overwrite it.
    let result = sqlx::query(
        "INSERT INTO beer_gtins(gtin,beer_id,source) VALUES ($1,$2,$3)
        ON CONFLICT (gtin) DO NOTHING",
    )
    .bind(gtin)
    .bind(beer)
    .bind(source.key())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1 || by_gtin(pool, gtin).await? == Some(beer))
}

/// Prefer full name, brewery and style matches. Strength differences remain
/// visible to the person holding the package and are never silently linked.
pub async fn candidates(pool: &PgPool, hint: &ProductHint) -> Result<Vec<BeerRow>, sqlx::Error> {
    let mut terms = hint
        .name
        .split_whitespace()
        .filter(|t| {
            !matches!(
                t.to_lowercase().as_str(),
                "ipa" | "øl" | "beer" | "pils" | "pilsner" | "lager" | "ale" | "stout" | "porter"
            )
        })
        .take(10)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        terms.push(&hint.name);
    }
    let brand = hint
        .brand
        .as_deref()
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("");
    let rows = sqlx::query_as::<_, BeerRow>(
        r#"
        SELECT b.*,br.name AS brewery_name,br.city AS brewery_city,br.country AS brewery_country
        FROM beers b JOIN breweries br ON br.id=b.brewery_id
        WHERE catalog_key(b.name)=catalog_key($1) OR NOT EXISTS (
          SELECT 1 FROM unnest($2::text[]) AS terms(term)
          WHERE strpos(lower(concat_ws(' ',b.name,br.name,b.style)),lower(term))=0
        )
        ORDER BY (catalog_key(b.name)=catalog_key($1)) DESC,
            (strpos(lower(br.name),lower($3))>0) DESC,
            (abs(b.abv-$4::float8)<0.05) DESC NULLS LAST,
            (strpos(lower(coalesce(b.style,'')),lower($5))>0) DESC,
            length(b.name),b.id
        LIMIT 5"#,
    )
    .bind(&hint.name)
    .bind(terms)
    .bind(brand)
    .bind(hint.abv)
    .bind(hint.style.as_deref().unwrap_or(""))
    .fetch_all(pool)
    .await?;
    let name = hint.name.to_lowercase();
    let exact = |row: &BeerRow| row.name.to_lowercase() == name;
    if rows.iter().any(exact) {
        Ok(rows.into_iter().filter(exact).collect())
    } else {
        Ok(rows)
    }
}

/// The scan form confirms both creation and linkage. A competing scan cannot
/// leave a duplicate beer or orphan brewery if the GTIN was claimed first.
pub async fn create_product(
    pool: &PgPool,
    code: &str,
    source: Source,
    name: &str,
    brewery: &str,
    style: Option<&str>,
    abv: Option<f64>,
) -> Result<BeerRow, ApiError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '3s'")
        .execute(&mut *tx)
        .await?;
    // Same lock order as the import. Only held across local queries.
    sqlx::query("LOCK TABLE breweries, beers IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    let ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM breweries WHERE catalog_key(name)=catalog_key($1) LIMIT 2",
    )
    .bind(brewery)
    .fetch_all(&mut *tx)
    .await?;
    let brewery_id = match ids.as_slice() {
        [] => {
            sqlx::query_scalar("INSERT INTO breweries(name) VALUES ($1) RETURNING id")
                .bind(brewery)
                .fetch_one(&mut *tx)
                .await?
        }
        [one] => *one,
        _ => {
            return Err(ApiError::Conflict(
                "Fleire bryggeri har dette namnet. Vel ølet i katalogen.".into(),
            ));
        }
    };
    let duplicate: bool = sqlx::query_scalar(
        r#"SELECT EXISTS (
            SELECT FROM beers
            WHERE brewery_id=$1 AND ($3::float8 IS NULL OR abv IS NULL OR abs(abv-$3)<0.05)
              AND (catalog_key(name)=catalog_key($2)
                OR catalog_key(name || ' ' || style)=catalog_key($2)
                OR catalog_key(name)=catalog_key($2 || ' ' || $4::text))
        )"#,
    )
    .bind(brewery_id)
    .bind(name)
    .bind(abv)
    .bind(style)
    .fetch_one(&mut *tx)
    .await?;
    if duplicate {
        return Err(ApiError::Conflict(
            "Ølet finst frå før. Vel det i katalogen og knyt koden dit.".into(),
        ));
    }
    let beer = sqlx::query_as::<_, BeerRow>(
        "WITH inserted AS (
        INSERT INTO beers (brewery_id,name,style,abv) VALUES ($1,$2,$3,$4) RETURNING *)
        SELECT b.*,br.name AS brewery_name,br.city AS brewery_city,br.country AS brewery_country
        FROM inserted b JOIN breweries br ON br.id=b.brewery_id",
    )
    .bind(brewery_id)
    .bind(name)
    .bind(style)
    .bind(abv)
    .fetch_one(&mut *tx)
    .await?;
    let saved = sqlx::query(
        "INSERT INTO beer_gtins(gtin,beer_id,source) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(code)
    .bind(beer.id)
    .bind(source.key())
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() == 0 {
        return Err(ApiError::Conflict(
            "Koden er allereie knytt til eit øl. Slå opp på nytt.".into(),
        ));
    }
    tx.commit().await?;
    Ok(beer)
}
