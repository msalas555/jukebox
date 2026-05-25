use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use std::collections::HashMap;
use crate::AppState;

pub async fn get_settings(State(s): State<AppState>) -> impl IntoResponse {
    let keys = ["theme", "volume", "kiosk_mode", "attract_timeout_secs", "auto_tag_on_scan"];
    let mut map = HashMap::new();
    for key in keys {
        if let Ok(Some(val)) = s.db.get_setting(key).await {
            map.insert(key.to_string(), val);
        }
    }
    Json(map)
}

#[derive(Deserialize)]
pub struct SetSettingReq { pub key: String, pub value: String }

pub async fn set_setting(State(s): State<AppState>, Json(req): Json<SetSettingReq>) -> impl IntoResponse {
    match s.db.set_setting(&req.key, &req.value).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
