use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use std::path::Path;
use crate::auth::AdminAuth;
use crate::AppState;

pub async fn get_state(State(s): State<AppState>) -> impl IntoResponse {
    Json(s.player.get_state())
}

#[derive(Deserialize)]
pub struct PlayReq { pub track_id: String }

pub async fn play(State(s): State<AppState>, _auth: AdminAuth, Json(req): Json<PlayReq>) -> impl IntoResponse {
    match s.db.get_track_with_metadata(&req.track_id).await {
        Ok(Some(t)) => {
            let artist = t.artist_name.clone();
            let album_id = t.album_id.clone();
            match s.player.play_file(Path::new(&t.file_path), &t.id, Some(&t.title), artist.as_deref(), album_id.as_deref(), t.duration_secs) {
                Ok(_) => { let _ = s.db.increment_play_count(&t.id).await; StatusCode::OK.into_response() }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            }
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn pause(State(s): State<AppState>) -> StatusCode { s.player.pause(); StatusCode::OK }
pub async fn resume(State(s): State<AppState>) -> StatusCode { s.player.resume(); StatusCode::OK }
pub async fn stop(State(s): State<AppState>) -> StatusCode { s.player.stop(); StatusCode::OK }

#[derive(Deserialize)]
pub struct VolReq { pub volume: u8 }

pub async fn set_volume(State(s): State<AppState>, Json(req): Json<VolReq>) -> StatusCode {
    s.player.set_volume(req.volume); StatusCode::OK
}

pub async fn next(State(s): State<AppState>, _auth: AdminAuth) -> impl IntoResponse {
    s.player.stop();
    match s.queue.advance_if_needed().await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn previous(State(s): State<AppState>, _auth: AdminAuth) -> impl IntoResponse {
    let prev_id = s.player.prev();
    match prev_id {
        Some(id) => match s.db.get_track_with_metadata(&id).await {
            Ok(Some(t)) => {
                let artist = t.artist_name.clone();
                let album_id = t.album_id.clone();
                match s.player.play_file(Path::new(&t.file_path), &t.id, Some(&t.title), artist.as_deref(), album_id.as_deref(), t.duration_secs) {
                    Ok(_) => { let _ = s.db.increment_play_count(&t.id).await; StatusCode::OK.into_response() }
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
                }
            }
            Ok(None) => StatusCode::NOT_FOUND.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        None => StatusCode::NO_CONTENT.into_response(),
    }
}
