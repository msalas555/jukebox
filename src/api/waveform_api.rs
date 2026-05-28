use crate::{waveform, AppState};
use axum::{extract::Path, extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct WaveformResponse {
    pub peaks: Vec<f32>,
    pub duration: f64,
}

#[derive(Deserialize)]
pub struct WaveformRequest {
    #[serde(default = "default_samples")]
    pub samples: usize,
}

fn default_samples() -> usize {
    200
}

pub async fn get_waveform(
    State(s): State<AppState>,
    Path(track_id): Path<String>,
) -> impl IntoResponse {
    match s.db.get_track(&track_id).await {
        Ok(Some(track)) => {
            if let Some(cached) = &track.waveform_data {
                if let Ok(peaks) = serde_json::from_str::<Vec<f32>>(cached) {
                    return Json(WaveformResponse {
                        peaks,
                        duration: track.duration_secs,
                    }).into_response();
                }
            }

            match waveform::generate_waveform(std::path::Path::new(&track.file_path), 200) {
                Ok(peaks) => {
                    if let Ok(json) = serde_json::to_string(&peaks) {
                        let _ = s.db.save_waveform(&track_id, &json).await;
                    }
                    Json(WaveformResponse {
                        peaks,
                        duration: track.duration_secs,
                    }).into_response()
                }
                Err(e) => {
                    tracing::error!("Failed to generate waveform: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!("Database error: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}