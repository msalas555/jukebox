use crate::{db::Database, events::{AppEvent, EventBus}};
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use tracing::{info, warn};

#[derive(Debug, Default)]
struct ItunesTrack {
    track_id: i64,
    persistent_id: Option<String>,
    name: Option<String>,
    location: Option<String>,
    play_count: Option<i64>,
    rating: Option<i64>,
}

#[derive(Debug, Default)]
struct ItunesPlaylist {
    name: String,
    persistent_id: Option<String>,
    track_ids: Vec<i64>,
}

pub async fn import_xml(db: &Database, events: &EventBus, xml_path: &str) -> Result<()> {
    info!("Importing iTunes XML: {}", xml_path);
    let content = std::fs::read_to_string(xml_path)
        .map_err(|e| anyhow!("Cannot read XML: {e}"))?;
    let (tracks, playlists) = parse_library_xml(&content)?;
    info!("Parsed {} tracks, {} playlists", tracks.len(), playlists.len());

    let mut itunes_to_db: HashMap<i64, String> = HashMap::new();
    for (itunes_id, track) in &tracks {
        let location = match &track.location {
            Some(l) => url_to_path(l),
            None => continue,
        };
        let db_track: Option<crate::db::models::Track> = sqlx::query_as(
            "SELECT * FROM tracks WHERE file_path = ? LIMIT 1"
        ).bind(&location).fetch_optional(&db.pool).await?;

        if let Some(t) = db_track {
            if let Some(pc) = track.play_count {
                let _ = sqlx::query("UPDATE tracks SET play_count = MAX(play_count, ?) WHERE id = ?")
                    .bind(pc).bind(&t.id).execute(&db.pool).await;
            }
            if let Some(r) = track.rating {
                let _ = sqlx::query("UPDATE tracks SET rating = ? WHERE id = ?")
                    .bind(r / 20).bind(&t.id).execute(&db.pool).await;
            }
            itunes_to_db.insert(*itunes_id, t.id);
        } else {
            warn!("Track not in library: {}", location);
        }
    }

    let skip = ["Music","Movies","TV Shows","Podcasts","iTunes U","Books","Library","Downloaded"];
    for playlist in &playlists {
        if playlist.name.is_empty() || skip.contains(&playlist.name.as_str()) { continue; }
        let db_pl = db.upsert_playlist(&playlist.name, "itunes", playlist.persistent_id.as_deref()).await?;
        let _ = sqlx::query("DELETE FROM playlist_tracks WHERE playlist_id = ?")
            .bind(&db_pl.id).execute(&db.pool).await;
        for (pos, itunes_id) in playlist.track_ids.iter().enumerate() {
            if let Some(db_id) = itunes_to_db.get(itunes_id) {
                let _ = db.add_playlist_track(&db_pl.id, db_id, pos as i64).await;
            }
        }
        info!("Imported playlist '{}' ({} tracks)", playlist.name, playlist.track_ids.len());
    }
    events.publish(AppEvent::LibraryUpdated);
    Ok(())
}

fn url_to_path(url: &str) -> String {
    let stripped = url.strip_prefix("file://localhost")
        .or_else(|| url.strip_prefix("file://")).unwrap_or(url);
    percent_encoding::percent_decode_str(stripped).decode_utf8_lossy().to_string()
}

fn parse_library_xml(xml: &str) -> Result<(HashMap<i64, ItunesTrack>, Vec<ItunesPlaylist>)> {
    let mut tracks: HashMap<i64, ItunesTrack> = HashMap::new();
    let mut playlists: Vec<ItunesPlaylist> = Vec::new();
    let mut in_tracks = false;
    let mut in_track = false;
    let mut in_playlists = false;
    let mut in_playlist = false;
    let mut in_pl_items = false;
    let mut current_track = ItunesTrack::default();
    let mut current_playlist = ItunesPlaylist::default();
    let mut last_key = String::new();

    for line in xml.lines() {
        let t = line.trim();
        if t == "<key>Tracks</key>" { in_tracks = true; continue; }
        if t == "<key>Playlists</key>" { in_tracks = false; in_playlists = true; continue; }

        if in_tracks && !in_track && t == "<dict>" { in_track = true; continue; }
        if in_track {
            if t == "</dict>" {
                if current_track.track_id != 0 {
                    tracks.insert(current_track.track_id, std::mem::take(&mut current_track));
                }
                in_track = false; continue;
            }
            if let Some(k) = extract_key(t) { last_key = k; continue; }
            let v = extract_value(t);
            match last_key.as_str() {
                "Track ID" => current_track.track_id = v.parse().unwrap_or(0),
                "Persistent ID" => current_track.persistent_id = Some(v),
                "Name" => current_track.name = Some(v),
                "Location" => current_track.location = Some(v),
                "Play Count" => current_track.play_count = v.parse().ok(),
                "Rating" => current_track.rating = v.parse().ok(),
                _ => {}
            }
            continue;
        }

        if in_playlists {
            if !in_playlist && t == "<dict>" { in_playlist = true; continue; }
            if in_playlist {
                if t == "<key>Playlist Items</key>" { in_pl_items = true; continue; }
                if in_pl_items {
                    if t == "</array>" { in_pl_items = false; continue; }
                    if let Some(id) = t.strip_prefix("<integer>").and_then(|s| s.strip_suffix("</integer>"))
                        .and_then(|s| s.parse::<i64>().ok()) {
                        current_playlist.track_ids.push(id);
                    }
                    continue;
                }
                if let Some(k) = extract_key(t) { last_key = k; continue; }
                let v = extract_value(t);
                match last_key.as_str() {
                    "Name" => current_playlist.name = v,
                    "Playlist Persistent ID" => current_playlist.persistent_id = Some(v),
                    _ => {}
                }
                if t == "</dict>" {
                    playlists.push(std::mem::take(&mut current_playlist));
                    in_playlist = false;
                }
            }
        }
    }
    Ok((tracks, playlists))
}

fn extract_key(line: &str) -> Option<String> {
    line.strip_prefix("<key>")?.strip_suffix("</key>").map(String::from)
}

fn extract_value(line: &str) -> String {
    for tag in &["string","integer","real","true","false","date"] {
        let o = format!("<{}>", tag);
        let c = format!("</{}>", tag);
        if let Some(inner) = line.strip_prefix(&o).and_then(|s| s.strip_suffix(&c)) {
            return inner.to_string();
        }
    }
    line.to_string()
}
