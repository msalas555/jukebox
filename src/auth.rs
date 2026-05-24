use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts, header::AUTHORIZATION},
};
use crate::AppState;

pub struct AdminAuth;

#[axum::async_trait]
impl FromRequestParts<AppState> for AdminAuth {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = parts.headers.get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(StatusCode::UNAUTHORIZED)?;

        match state.db.get_session(&token).await {
            Ok(Some(_)) => Ok(AdminAuth),
            _ => Err(StatusCode::UNAUTHORIZED),
        }
    }
}

pub async fn validate_admin_token(db: &crate::db::Database, token: &str) -> bool {
    matches!(db.get_session(token).await, Ok(Some(_)))
}
