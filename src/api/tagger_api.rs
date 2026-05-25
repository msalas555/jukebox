use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use tracing::error;

use crate::{tagger, AppState};
use crate::auth::AdminAuth;

#[derive(Deserialize)]
pub struct ApplyTagRequest {
    pub candidate_index: Option<usize>,
}

#[derive(Serialize)]
pub struct TagLookupResponse {
    pub candidates: Vec<tagger::TagResult>,
}

#[derive(Serialize)]
pub struct AutoTagAllResponse {
    pub tagged: usize,
    pub total: usize,
    pub failures: Vec<tagger::AutoTagFailure>,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

pub async fn search_track_candidates(
    State(s): State<AppState>,
    Path(track_id): Path<String>,
) -> impl IntoResponse {
    match tagger::search_track_candidates(&track_id, &s.db).await {
        Ok(candidates) => Json(TagLookupResponse { candidates }).into_response(),
        Err(e) => {
            error!("Lookup failed for track {track_id}: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() })).into_response()
        }
    }
}

pub async fn apply_tag_to_track(
    State(s): State<AppState>,
    _auth: AdminAuth,
    Path(track_id): Path<String>,
    Json(req): Json<ApplyTagRequest>,
) -> impl IntoResponse {
    match tagger::auto_tag_track(&s.db, &track_id, &s.events, req.candidate_index).await {
        Ok(result) => Json(result).into_response(),
        Err(e) => {
            error!("Auto-tag failed for track {track_id}: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() })).into_response()
        }
    }
}

pub async fn apply_tag_to_album(
    State(s): State<AppState>,
    _auth: AdminAuth,
    Path(album_id): Path<String>,
) -> impl IntoResponse {
    match tagger::auto_tag_album(&s.db, &album_id, &s.events).await {
        Ok(failures) => Json(failures).into_response(),
        Err(e) => {
            error!("Auto-tag failed for album {album_id}: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() })).into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct AutoTagAllRequest {
    pub force: Option<bool>,
}

pub async fn auto_tag_all(
    State(s): State<AppState>,
    _auth: AdminAuth,
    Json(req): Json<AutoTagAllRequest>,
) -> impl IntoResponse {
    let force = req.force.unwrap_or(false);
    match tagger::auto_tag_missing(&s.db, &s.events, force).await {
        Ok((tagged, total, failures)) => Json(AutoTagAllResponse { tagged, total, failures }).into_response(),
        Err(e) => {
            error!("Auto-tag all failed: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() })).into_response()
        }
    }
}
