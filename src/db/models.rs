use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist_id: Option<String>,
    pub year: Option<i64>,
    pub artwork_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub duration_secs: f64,
    pub file_path: String,
    pub file_size: Option<i64>,
    pub file_mtime: Option<i64>,
    pub codec: Option<String>,
    pub bitrate: Option<i64>,
    pub play_count: i64,
    pub rating: Option<i64>,
    pub itunes_persistent_id: Option<String>,
    pub genre: Option<String>,
    pub last_tagged_at: Option<String>,
    pub waveform_data: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub source: String,
    pub itunes_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct QueueEntry {
    pub id: String,
    pub track_id: String,
    pub position: i64,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct QueueEntryWithMeta {
    pub id: String,
    pub track_id: String,
    pub position: i64,
    pub added_at: String,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LibrarySource {
    pub id: String,
    pub path: String,
    pub enabled: i64,
    pub last_scanned: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TrackRow {
    pub id: String,
    pub title: String,
    pub artist_name: Option<String>,
    pub album_title: Option<String>,
    pub album_id: Option<String>,
    pub album_year: Option<i64>,
    pub track_number: Option<i64>,
    pub duration_secs: f64,
    pub file_path: String,
    pub codec: Option<String>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LibrarySourceStats {
    pub id: String,
    pub path: String,
    pub enabled: i64,
    pub last_scanned: Option<String>,
    pub track_count: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Session {
    pub token: String,
    pub user_id: String,
    pub created_at: String,
}
