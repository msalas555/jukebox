use crate::{db::Database, events::{AppEvent, EventBus}, player::Player};
use anyhow::Result;
use std::{path::Path, sync::Arc, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use tracing::{error, info};

pub struct QueueManager {
    db: Database,
    events: EventBus,
    player: Player,
    radio_mode: AtomicBool,
}

impl QueueManager {
    pub fn new(db: Database, events: EventBus, player: Player) -> Self {
        Self { 
            db, 
            events, 
            player,
            radio_mode: AtomicBool::new(false),
        }
    }

    pub fn set_radio_mode(&self, enabled: bool) {
        self.radio_mode.store(enabled, Ordering::Relaxed);
    }

    pub fn is_radio_mode(&self) -> bool {
        self.radio_mode.load(Ordering::Relaxed)
    }

    pub async fn add(&self, track_id: &str) -> Result<()> {
        self.db.queue_add(track_id).await?;
        self.events.publish(AppEvent::QueueUpdated);
        Ok(())
    }

    pub async fn remove(&self, entry_id: &str) -> Result<()> {
        self.db.queue_remove(entry_id).await?;
        self.events.publish(AppEvent::QueueUpdated);
        Ok(())
    }

    pub async fn clear(&self) -> Result<()> {
        self.db.queue_clear().await?;
        self.events.publish(AppEvent::QueueUpdated);
        Ok(())
    }

    pub async fn advance_if_needed(&self) -> Result<()> {
        if !self.player.is_finished() { return Ok(()); }
        if let Some(entry) = self.db.queue_pop_first().await? {
            if let Some(track) = self.db.get_track_with_metadata(&entry.track_id).await? {
                info!("Advancing to: {}", track.title);
                let artist = track.artist_name.clone();
                let album_id = track.album_id.clone();
                match self.player.play_file(Path::new(&track.file_path), &track.id, Some(&track.title), artist.as_deref(), album_id.as_deref(), track.duration_secs) {
                    Ok(_) => {
                        let _ = self.db.increment_play_count(&track.id).await;
                        self.events.publish(AppEvent::QueueUpdated);
                        self.maybe_add_radio_tracks(&track.id).await;
                    }
                    Err(e) => error!("Playback error: {e}"),
                }
            }
        }
        Ok(())
    }

    async fn maybe_add_radio_tracks(&self, last_track_id: &str) {
        if !self.radio_mode.load(Ordering::Relaxed) { return; }
        
        // Check queue length
        match self.db.queue_count().await {
            Ok(count) if count < 3 => {
                // Add similar tracks
                match self.db.get_similar_tracks(last_track_id, 5).await {
                    Ok(similar) => {
                        for track in similar.iter().take(3) {
                            if let Err(e) = self.db.queue_add(&track.id).await {
                                error!("Failed to add radio track: {}", e);
                            }
                        }
                        if !similar.is_empty() {
                            self.events.publish(AppEvent::QueueUpdated);
                            info!("Radio mode added {} similar tracks", similar.len().min(3));
                        }
                    }
                    Err(e) => error!("Failed to get similar tracks: {}", e),
                }
            }
            Ok(_) => { /* Queue has enough tracks */ }
            Err(e) => error!("Failed to check queue count: {}", e),
        }
    }

    pub async fn run_loop(self: Arc<Self>) {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            if let Err(e) = self.advance_if_needed().await {
                error!("Queue loop: {e}");
            }
        }
    }
}
