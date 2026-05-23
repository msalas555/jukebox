use crate::{db::{queries::TrackInsert, Database}, events::{AppEvent, EventBus, ScanCompleteEvent, ScanProgressEvent}};
use anyhow::Result;
use lofty::{read_from_path, AudioFile, TaggedFileExt, ItemKey};
use std::{path::Path, time::SystemTime};
use tracing::{debug, info, warn};
use walkdir::WalkDir;

const AUDIO_EXT: &[&str] = &["mp3","flac","ogg","m4a","aac","wav","aiff","aif","opus","wv","ape"];

pub async fn scan_directory(db: &Database, events: &EventBus, source_path: &str) -> Result<()> {
    info!("Scanning: {}", source_path);
    let (mut scanned, mut added) = (0usize, 0usize);

    for entry in WalkDir::new(source_path).follow_links(true).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() { continue; }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !AUDIO_EXT.contains(&ext.as_str()) { continue; }
        scanned += 1;
        if scanned % 50 == 0 {
            events.publish(AppEvent::ScanProgress(ScanProgressEvent {
                source: source_path.to_string(), scanned, added,
            }));
        }
        match process_file(db, path).await {
            Ok(true) => added += 1,
            Ok(false) => {}
            Err(e) => warn!("Skipping {}: {e}", path.display()),
        }
    }
    let _ = db.touch_source_scan(source_path).await;
    events.publish(AppEvent::ScanComplete(ScanCompleteEvent {
        source: source_path.to_string(), total: scanned, added,
    }));
    events.publish(AppEvent::LibraryUpdated);
    info!("Scan done: {scanned} scanned, {added} added");
    Ok(())
}

async fn process_file(db: &Database, path: &Path) -> Result<bool> {
    let path_str = path.to_string_lossy().to_string();
    let meta = std::fs::metadata(path)?;
    let mtime = meta.modified().ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    let size = meta.len() as i64;

    let existing: Option<crate::db::models::Track> = sqlx::query_as(
        "SELECT * FROM tracks WHERE file_path = ? LIMIT 1"
    ).bind(&path_str).fetch_optional(&db.pool).await?;
    if let Some(ref t) = existing {
        if t.file_mtime == mtime { return Ok(false); }
    }

    let tagged = read_from_path(path)?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let title = tag.and_then(|t| t.get_string(&ItemKey::TrackTitle).map(String::from))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().to_string());
    let artist_name = tag.and_then(|t| t.get_string(&ItemKey::TrackArtist).map(String::from))
        .or_else(|| tag.and_then(|t| t.get_string(&ItemKey::AlbumArtist).map(String::from)));
    let album_title = tag.and_then(|t| t.get_string(&ItemKey::AlbumTitle).map(String::from));
    let year: Option<i64> = tag.and_then(|t| t.get_string(&ItemKey::Year).map(String::from))
        .and_then(|y| y.parse().ok());
    let track_number: Option<i64> = tag.and_then(|t| t.get_string(&ItemKey::TrackNumber).map(String::from))
        .and_then(|n| n.split('/').next().and_then(|x| x.parse().ok()));
    let disc_number: Option<i64> = tag.and_then(|t| t.get_string(&ItemKey::DiscNumber).map(String::from))
        .and_then(|n| n.split('/').next().and_then(|x| x.parse().ok()));
    let genre = tag.and_then(|t| t.get_string(&ItemKey::Genre).map(String::from));
    let duration_secs = tagged.properties().duration().as_secs_f64();
    let bitrate = tagged.properties().overall_bitrate().map(|b| b as i64);
    let codec = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase());

    let artist = if let Some(name) = artist_name {
        Some(db.upsert_artist(&name).await?)
    } else { None };

    let album = if let Some(atitle) = album_title {
        let album = db.upsert_album(&atitle, artist.as_ref().map(|a| a.id.as_str()), year).await?;
        if album.artwork_path.is_none() {
            if let Some(tag) = tag {
                if let Some(pic) = tag.pictures().first() {
                    let data_dir = dirs::data_local_dir()
                        .unwrap_or_else(|| std::path::PathBuf::from("."))
                        .join("jukebox").join("artwork");
                    std::fs::create_dir_all(&data_dir)?;
                    let art_path = data_dir.join(format!("{}.jpg", album.id));
                    if !art_path.exists() {
                        std::fs::write(&art_path, pic.data())?;
                        let _ = db.set_album_artwork(&album.id, &art_path.to_string_lossy()).await;
                    }
                }
            }
        }
        Some(album)
    } else { None };

    db.upsert_track(&TrackInsert {
        title, artist_id: artist.map(|a| a.id),
        album_id: album.map(|a| a.id), track_number, disc_number,
        duration_secs, file_path: path_str, file_size: Some(size),
        file_mtime: mtime, codec, bitrate, itunes_persistent_id: None,
        genre,
    }).await?;
    debug!("Indexed: {}", path.display());
    Ok(true)
}
