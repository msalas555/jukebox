use axum::{extract::{Path, State}, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use crate::AppState;
use crate::auth::AdminAuth;

pub async fn list_queue(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.queue_list_with_meta().await {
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

pub async fn clear_queue(State(s): State<AppState>, _auth: AdminAuth) -> impl IntoResponse {
    match s.queue.clear().await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ReorderReq {
    pub entry_id: String,
    pub new_position: i64,
}

pub async fn reorder_queue(State(s): State<AppState>, Json(req): Json<ReorderReq>) -> impl IntoResponse {
    match s.db.queue_reorder(&req.entry_id, req.new_position).await {
        Ok(_) => {
            s.events.publish(crate::events::AppEvent::QueueUpdated);
            StatusCode::OK.into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct MoveReq {
    pub entry_id: String,
    pub target_id: String,
}

pub async fn move_before(State(s): State<AppState>, Json(req): Json<MoveReq>) -> impl IntoResponse {
    match s.db.queue_move_before(&req.entry_id, &req.target_id).await {
        Ok(_) => {
            s.events.publish(crate::events::AppEvent::QueueUpdated);
            StatusCode::OK.into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn move_after(State(s): State<AppState>, Json(req): Json<MoveReq>) -> impl IntoResponse {
    match s.db.queue_move_after(&req.entry_id, &req.target_id).await {
        Ok(_) => {
            s.events.publish(crate::events::AppEvent::QueueUpdated);
            StatusCode::OK.into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
