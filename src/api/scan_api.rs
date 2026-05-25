use axum::{extract::{Path, State}, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use crate::AppState;
use crate::auth::AdminAuth;

pub async fn list_sources(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.list_sources().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_sources_stats(State(s): State<AppState>) -> impl IntoResponse {
    match s.db.list_sources_with_stats().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct AddSourceReq { pub path: String }

pub async fn add_source(State(s): State<AppState>, _auth: AdminAuth, Json(req): Json<AddSourceReq>) -> impl IntoResponse {
    match s.db.add_source(&req.path).await {
        Ok(src) => Json(src).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn remove_source(State(s): State<AppState>, _auth: AdminAuth, Path(id): Path<String>) -> impl IntoResponse {
    match s.db.remove_source(&id).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn trigger_scan(State(s): State<AppState>, _auth: AdminAuth) -> impl IntoResponse {
    let db = s.db.clone();
    let events = s.events.clone();
    tokio::spawn(async move {
        if let Ok(sources) = db.list_sources().await {
            for src in sources.iter().filter(|s| s.enabled != 0) {
                let _ = crate::scanner::scan_directory(&db, &events, &src.path).await;
            }
        }
        let auto_tag = db.get_setting("auto_tag_on_scan").await
            .ok().flatten()
            .map(|v| v == "true")
            .unwrap_or(false);
        if auto_tag {
            let _ = crate::tagger::auto_tag_missing(&db, &events, false).await;
        }
    });
    StatusCode::ACCEPTED
}

#[derive(Deserialize)]
pub struct ItunesReq { pub xml_path: String }

pub async fn import_itunes(State(s): State<AppState>, _auth: AdminAuth, Json(req): Json<ItunesReq>) -> impl IntoResponse {
    let db = s.db.clone();
    let events = s.events.clone();
    let xml_path = req.xml_path.clone();
    tokio::spawn(async move {
        let _ = crate::importers::itunes::import_xml(&db, &events, &xml_path).await;
    });
    StatusCode::ACCEPTED
}
