use chrono::{DateTime, Utc};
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

pub async fn by_untappd_id(pool: &PgPool, id: i64) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM beers WHERE untappd_id=$1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn link_product(pool: &PgPool, beer: Uuid, gtin: &str) -> Result<bool, sqlx::Error> {
    // A second contributor can confirm a mapping, but cannot overwrite it.
    let result = sqlx::query(
        "INSERT INTO beer_gtins(gtin,beer_id) VALUES ($1,$2)
        ON CONFLICT (gtin) DO NOTHING",
    )
    .bind(gtin)
    .bind(beer)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1 || by_gtin(pool, gtin).await? == Some(beer))
}
