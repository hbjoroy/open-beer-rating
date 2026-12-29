use chrono::{DateTime, Utc};
use open_tappd_domain::models::tasting::ServingStyle;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct TastingRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub beer_id: Uuid,
    pub score: i32,
    pub serving_style: Option<ServingStyle>,
    pub notes_encrypted: Option<Vec<u8>>,
    pub location_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub tasted_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub has_photo: bool,
}

#[derive(Debug, FromRow)]
pub struct TastingWithDetailsRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub beer_id: Uuid,
    pub beer_name: String,
    pub brewery_name: String,
    pub score: i32,
    pub serving_style: Option<ServingStyle>,
    pub notes_encrypted: Option<Vec<u8>>,
    pub location_id: Option<Uuid>,
    pub location_name: Option<String>,
    pub session_id: Option<Uuid>,
    pub session_name: Option<String>,
    pub tasted_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub has_photo: bool,
}

#[derive(Debug, FromRow)]
pub struct TastingAggregateRow {
    pub average_score: Option<f64>,
    pub tasting_count: Option<i64>,
}

pub async fn create_tasting(
    pool: &PgPool,
    user_id: Uuid,
    beer_id: Uuid,
    score: i32,
    serving_style: Option<ServingStyle>,
    notes_encrypted: Option<&[u8]>,
    location_id: Option<Uuid>,
    session_id: Option<Uuid>,
    tasted_at: DateTime<Utc>,
    submission_id: Option<Uuid>,
) -> Result<Option<TastingRow>, sqlx::Error> {
    sqlx::query_as::<_, TastingRow>(
        r#"
        INSERT INTO tastings (user_id, beer_id, score, serving_style, notes_encrypted, location_id, session_id, tasted_at, submission_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        ON CONFLICT (user_id, submission_id) WHERE submission_id IS NOT NULL DO NOTHING
        RETURNING id, user_id, beer_id, score, serving_style, notes_encrypted, location_id, session_id,
                  tasted_at, created_at, updated_at, false AS has_photo
        "#,
    )
    .bind(user_id)
    .bind(beer_id)
    .bind(score)
    .bind(serving_style)
    .bind(notes_encrypted)
    .bind(location_id)
    .bind(session_id)
    .bind(tasted_at)
    .bind(submission_id)
    .fetch_optional(pool)
    .await
}

/// Fetch in a separate statement so a concurrent committed winner is visible.
pub async fn find_submission(
    pool: &PgPool,
    user: Uuid,
    submission: Uuid,
) -> Result<Option<TastingRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, beer_id, score, serving_style, notes_encrypted,
                location_id, session_id, tasted_at, created_at, updated_at,
                EXISTS (SELECT 1 FROM tasting_photos p WHERE p.tasting_id = tastings.id) AS has_photo
         FROM tastings WHERE user_id = $1 AND submission_id = $2",
    )
    .bind(user)
    .bind(submission)
    .fetch_optional(pool)
    .await
}

pub async fn get_tasting(pool: &PgPool, id: Uuid) -> Result<Option<TastingRow>, sqlx::Error> {
    sqlx::query_as::<_, TastingRow>(
        r#"
        SELECT id, user_id, beer_id, score, serving_style, notes_encrypted,
               location_id, session_id,
               tasted_at, created_at, updated_at,
               EXISTS (SELECT 1 FROM tasting_photos p WHERE p.tasting_id = tastings.id) AS has_photo
        FROM tastings WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn update_tasting(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    score: i32,
    serving_style: Option<ServingStyle>,
    notes_encrypted: Option<&[u8]>,
    location_id: Option<Uuid>,
) -> Result<Option<TastingRow>, sqlx::Error> {
    sqlx::query_as::<_, TastingRow>(
        r#"
        UPDATE tastings
        SET score = $3, serving_style = $4, notes_encrypted = $5, location_id = $6, updated_at = now()
        WHERE id = $1 AND user_id = $2
        RETURNING id, user_id, beer_id, score, serving_style, notes_encrypted, location_id, session_id,
                  tasted_at, created_at, updated_at,
                  EXISTS (SELECT 1 FROM tasting_photos p WHERE p.tasting_id = tastings.id) AS has_photo
        "#,
    )
    .bind(id)
    .bind(user_id)
    .bind(score)
    .bind(serving_style)
    .bind(notes_encrypted)
    .bind(location_id)
    .fetch_optional(pool)
    .await
}

pub async fn delete_tasting(pool: &PgPool, id: Uuid, user_id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM tastings WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn get_user_tastings(
    pool: &PgPool,
    user_id: Uuid,
    beer_id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TastingWithDetailsRow>, sqlx::Error> {
    sqlx::query_as::<_, TastingWithDetailsRow>(
        r#"
        SELECT t.id, t.user_id, t.beer_id, b.name as beer_name, br.name as brewery_name,
               t.score, t.serving_style, t.notes_encrypted,
               l.id as location_id, l.name as location_name,
               t.session_id, ts.name as session_name,
               t.tasted_at, t.created_at,
               EXISTS (SELECT 1 FROM tasting_photos p WHERE p.tasting_id = t.id) AS has_photo
        FROM tastings t
        JOIN beers b ON b.id = t.beer_id
        JOIN breweries br ON br.id = b.brewery_id
        LEFT JOIN locations l ON l.id = t.location_id
        LEFT JOIN tasting_sessions ts ON ts.id = t.session_id
        WHERE t.user_id = $1
          AND ($4::uuid IS NULL OR t.beer_id = $4)
        ORDER BY t.tasted_at DESC, t.created_at DESC, t.id DESC
        LIMIT $2 OFFSET $3
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .bind(beer_id)
    .fetch_all(pool)
    .await
}

/// Get tastings for a specific beer.
/// Uses latest-per-user aggregation to prevent score stuffing.
pub async fn get_beer_aggregate(
    pool: &PgPool,
    beer_id: Uuid,
) -> Result<TastingAggregateRow, sqlx::Error> {
    sqlx::query_as::<_, TastingAggregateRow>(
        r#"
        SELECT
            AVG(score::float) as average_score,
            COUNT(*) as tasting_count
        FROM (
            SELECT DISTINCT ON (user_id) score
            FROM tastings
            WHERE beer_id = $1
            ORDER BY user_id, tasted_at DESC, created_at DESC, id DESC
        ) latest
        "#,
    )
    .bind(beer_id)
    .fetch_one(pool)
    .await
}

/// Total tasting count for a beer (all tastings, not deduplicated)
pub async fn count_beer_tastings(pool: &PgPool, beer_id: Uuid) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tastings WHERE beer_id = $1")
        .bind(beer_id)
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

/// Get tastings within a session
pub async fn get_session_tastings(
    pool: &PgPool,
    session_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<TastingWithDetailsRow>, sqlx::Error> {
    sqlx::query_as::<_, TastingWithDetailsRow>(
        r#"
        SELECT t.id, t.user_id, t.beer_id, b.name as beer_name, br.name as brewery_name,
               t.score, t.serving_style, t.notes_encrypted,
               l.id as location_id, l.name as location_name,
               t.session_id, ts.name as session_name,
               t.tasted_at, t.created_at, false AS has_photo
        FROM tastings t
        JOIN beers b ON b.id = t.beer_id
        JOIN breweries br ON br.id = b.brewery_id
        LEFT JOIN locations l ON l.id = t.location_id
        LEFT JOIN tasting_sessions ts ON ts.id = t.session_id
        WHERE t.session_id = $1
        ORDER BY t.tasted_at DESC, t.created_at DESC, t.id DESC
        LIMIT $2 OFFSET $3
        "#,
    )
    .bind(session_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

// --- Badge support queries (use tastings instead of ratings) ---

pub async fn count_user_tastings(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tastings WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

pub async fn count_user_unique_beers(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    let row: (i64,) =
        sqlx::query_as("SELECT COUNT(DISTINCT beer_id) FROM tastings WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    Ok(row.0)
}

pub async fn count_user_unique_styles(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(DISTINCT b.style)
        FROM tastings t
        JOIN beers b ON b.id = t.beer_id
        WHERE t.user_id = $1 AND b.style IS NOT NULL
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

pub async fn max_tastings_same_brewery(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    let row: Option<(i64,)> = sqlx::query_as(
        r#"
        SELECT COUNT(DISTINCT t.beer_id) as cnt
        FROM tastings t
        JOIN beers b ON b.id = t.beer_id
        WHERE t.user_id = $1
        GROUP BY b.brewery_id
        ORDER BY cnt DESC
        LIMIT 1
        "#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0).unwrap_or(0))
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct LatestScore {
    beer_id: Uuid,
    score: i32,
}

/// Use the same total order as the diary, including imported ties.
pub async fn latest_scores(
    pool: &PgPool,
    owner: Uuid,
    beers: &[Uuid],
) -> Result<Vec<LatestScore>, sqlx::Error> {
    sqlx::query_as(
        "SELECT DISTINCT ON (beer_id) beer_id, score FROM tastings
         WHERE user_id = $1 AND beer_id = ANY($2)
         ORDER BY beer_id, tasted_at DESC, created_at DESC, id DESC",
    )
    .bind(owner)
    .bind(beers)
    .fetch_all(pool)
    .await
}
