use crate::{db::Database, events::{AppEvent, EventBus}, player::Player};
use anyhow::Result;
use std::{path::Path, sync::Arc, time::Duration};
use tracing::{error, info};

pub struct QueueManager {
    db: Database,
    events: EventBus,
    player: Player,
}

impl QueueManager {
    pub fn new(db: Database, events: EventBus, player: Player) -> Self {
        Self { db, events, player }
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
                match self.player.play_file(Path::new(&track.file_path), &track.id, Some(&track.title), artist.as_deref(), track.duration_secs) {
                    Ok(_) => {
                        let _ = self.db.increment_play_count(&track.id).await;
                        self.events.publish(AppEvent::QueueUpdated);
                    }
                    Err(e) => error!("Playback error: {e}"),
                }
            }
        }
        Ok(())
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
