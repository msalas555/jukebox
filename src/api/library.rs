use axum::{extract::{Path, Query, State}, http::{header, StatusCode}, response::{IntoResponse, Response}, Json};
use rand::Rng;
use serde::Deserialize;
use std::sync::OnceLock;
use crate::AppState;

static FALLBACKS: OnceLock<Vec<std::path::PathBuf>> = OnceLock::new();

fn load_fallbacks(fallbacks_dir: &std::path::Path) -> &Vec<std::path::PathBuf> {
    FALLBACKS.get_or_init(|| {
        let mut paths = Vec::new();
        if let Ok(entries) = std::fs::read_dir(fallbacks_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        if matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp") {
                            paths.push(p);
                        }
                    }
                }
            }
        }
        paths
    })
}

fn serve_fallback(fallbacks: &[std::path::PathBuf]) -> Response {
    if fallbacks.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let idx = rand::thread_rng().gen_range(0..fallbacks.len());
    let path = &fallbacks[idx];
    let mime = match path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    match std::fs::read(path) {
        Ok(data) => (
            [(header::CONTENT_TYPE, mime),
             (header::CACHE_CONTROL, "public, max-age=3600")],
            data,
        ).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn serve_artwork(State(s): State<AppState>, Path(album_id): Path<String>) -> Response {
    let album: Option<crate::db::models::Album> = sqlx::query_as(
        "SELECT * FROM albums WHERE id = ? LIMIT 1"
    ).bind(&album_id).fetch_optional(&s.db.pool).await.unwrap_or(None);

    if let Some(album) = album {
        if let Some(path) = album.artwork_path {
            if let Ok(data) = std::fs::read(&path) {
                return (
                    [(header::CONTENT_TYPE, "image/jpeg"),
                     (header::CACHE_CONTROL, "public, max-age=86400")],
                    data,
                ).into_response();
            }
        }
    }

    let fallbacks_dir = s.web_dir.join("fallbacks");
    serve_fallback(load_fallbacks(&fallbacks_dir))
}

pub async fn serve_random_artwork(State(s): State<AppState>) -> Response {
    let fallbacks_dir = s.web_dir.join("fallbacks");
    serve_fallback(load_fallbacks(&fallbacks_dir))
}

pub async fn list_artists(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.list_artists().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_albums(State(s): State<AppState>, Query(p): Query<AlbumParams>) -> impl IntoResponse {
    match p.artist_id {
        Some(aid) => match s.db.list_albums_by_artist(&aid).await {
            Ok(v) => Json(v).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        None => match s.db.list_albums().await {
            Ok(v) => Json(v).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
    }
}

pub async fn album_tracks(State(s): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match s.db.get_tracks_for_album(&id).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

    pub async fn list_tracks(State(s): State<AppState>) -> impl IntoResponse {
        match s.db.list_tracks().await {
            Ok(v) => Json(v).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    pub async fn list_tracks_full(State(s): State<AppState>) -> impl IntoResponse {
        match s.db.list_tracks_with_metadata().await {
            Ok(v) => Json(v).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

#[derive(Deserialize)]
pub struct AlbumParams { pub artist_id: Option<String> }

#[derive(Deserialize)]
pub struct SearchParams { pub q: String }

#[derive(Deserialize)]
pub struct GenreParams { pub genre: String }

pub async fn search(State(s): State<AppState>, Query(p): Query<SearchParams>) -> impl IntoResponse {
    match s.db.search_tracks(&p.q).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_playlists(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.list_playlists().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn playlist_tracks(State(s): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match s.db.get_playlist_tracks(&id).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_genres(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.list_genres().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn genre_tracks(State(s): State<AppState>, Query(p): Query<GenreParams>) -> impl IntoResponse {
    match s.db.get_tracks_by_genre(&p.genre).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
