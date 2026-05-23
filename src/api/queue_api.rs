use axum::{extract::{Path, State}, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use crate::AppState;

pub async fn list_queue(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.queue_list().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct QueueAddReq { pub track_id: String }

pub async fn add_to_queue(State(s): State<AppState>, Json(req): Json<QueueAddReq>) -> impl IntoResponse {
    match s.queue.add(&req.track_id).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn remove_from_queue(State(s): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match s.queue.remove(&id).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn clear_queue(State(s): State<AppState>) -> impl IntoResponse {
    match s.queue.clear().await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
