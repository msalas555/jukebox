use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum AppEvent {
    PlayerState(PlayerStateEvent),
    QueueUpdated,
    ScanProgress(ScanProgressEvent),
    ScanComplete(ScanCompleteEvent),
    LibraryUpdated,
    RadioModeChanged(bool),
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerStateEvent {
    pub status: String,
    pub track_id: Option<String>,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub album_id: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgressEvent {
    pub source: String,
    pub scanned: usize,
    pub added: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanCompleteEvent {
    pub source: String,
    pub total: usize,
    pub added: usize,
}

#[derive(Clone)]
pub struct EventBus {
    inner: Arc<broadcast::Sender<AppEvent>>,
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(256);
        Self { inner: Arc::new(tx) }
    }
    pub fn publish(&self, event: AppEvent) { let _ = self.inner.send(event); }
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> { self.inner.subscribe() }
}
