use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};
use crate::AppState;

#[derive(Serialize)]
pub struct RadioModeState {
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct SetRadioModeReq {
    pub enabled: bool,
}

pub async fn get_radio_mode(State(s): State<AppState>) -> impl IntoResponse {
    Json(RadioModeState {
        enabled: s.queue.is_radio_mode(),
    })
}

pub async fn set_radio_mode(State(s): State<AppState>, Json(req): Json<SetRadioModeReq>) -> impl IntoResponse {
    s.queue.set_radio_mode(req.enabled);
    s.events.publish(crate::events::AppEvent::RadioModeChanged(req.enabled));
    StatusCode::OK
}