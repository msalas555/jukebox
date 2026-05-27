use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};
use crate::{AppState, auth::AdminAuth};

#[derive(Serialize)]
pub struct AudioDevice {
    pub name: String,
    pub is_default: bool,
    pub is_current: bool,
}

#[derive(Deserialize)]
pub struct SetDeviceReq {
    pub device: String,
}

pub async fn list_devices() -> impl IntoResponse {
    let devices = crate::player::Player::enumerate_output_devices();
    Json(devices)
}

pub async fn list_devices_with_current(State(s): State<AppState>) -> impl IntoResponse {
    let mut devices = crate::player::Player::enumerate_output_devices();
    let current = s.db.get_setting("audio_output_device").await.ok().flatten();
    
    for device in &mut devices {
        if let Some(ref current_name) = current {
            device.is_current = device.name == *current_name;
        } else {
            device.is_current = device.is_default;
        }
    }
    
    Json(devices)
}

pub async fn set_device(State(s): State<AppState>, _auth: AdminAuth, Json(req): Json<SetDeviceReq>) -> impl IntoResponse {
    // Validate device exists
    let devices = crate::player::Player::enumerate_output_devices();
    if !devices.iter().any(|d| d.name == req.device) {
        return (StatusCode::BAD_REQUEST, "Device not found").into_response();
    }
    
    // Store in settings
    if let Err(e) = s.db.set_setting("audio_output_device", &req.device).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }

    // Hot-swap the output device immediately
    if !s.player.switch_device(&req.device) {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to switch audio device").into_response();
    }

    StatusCode::OK.into_response()
}
