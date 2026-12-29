use sqlx::PgPool;
use std::sync::Arc;
use open_tappd_webauthn::WebAuthn;

#[derive(Clone)]
pub struct AppState {
    pub products: Option<Arc<crate::products::Sources>>,
    pub pool: PgPool,
    pub identity: Option<crate::identity::IdentityConfig>,
    pub email_recovery: Option<crate::email_recovery::RecoveryConfig>,
    pub encryption_key: [u8; 32],
    pub jwt_secret: String,
    pub webauthn: Arc<WebAuthn>,
}
