use super::{models::*, Database};
use anyhow::Result;
use uuid::Uuid;

pub struct TrackInsert {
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
    pub itunes_persistent_id: Option<String>,
    pub genre: Option<String>,
}

fn sort_name(name: &str) -> String {
    let lower = name.to_lowercase();
    for prefix in &["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    lower
}

impl Database {
    pub async fn upsert_artist(&self, name: &str) -> Result<Artist> {
        let sort_name = sort_name(name);
        let existing: Option<Artist> = sqlx::query_as(
            "SELECT * FROM artists WHERE name = ? COLLATE NOCASE LIMIT 1"
        ).bind(name).fetch_optional(&self.pool).await?;
        if let Some(a) = existing { return Ok(a); }
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO artists(id, name, sort_name) VALUES (?, ?, ?)")
            .bind(&id).bind(name).bind(&sort_name)
            .execute(&self.pool).await?;
        Ok(Artist { id, name: name.to_string(), sort_name, created_at: String::new() })
    }

    pub async fn list_artists(&self) -> Result<Vec<Artist>> {
        Ok(sqlx::query_as("SELECT * FROM artists ORDER BY sort_name COLLATE NOCASE")
            .fetch_all(&self.pool).await?)
    }

    pub async fn upsert_album(&self, title: &str, artist_id: Option<&str>, year: Option<i64>) -> Result<Album> {
        let existing: Option<Album> = sqlx::query_as(
            "SELECT * FROM albums WHERE title = ? COLLATE NOCASE AND (artist_id = ? OR artist_id IS NULL) LIMIT 1"
        ).bind(title).bind(artist_id).fetch_optional(&self.pool).await?;
        if let Some(a) = existing { return Ok(a); }
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO albums(id, title, artist_id, year) VALUES (?, ?, ?, ?)")
            .bind(&id).bind(title).bind(artist_id).bind(year)
            .execute(&self.pool).await?;
        Ok(Album { id, title: title.to_string(), artist_id: artist_id.map(String::from),
            year, artwork_path: None, created_at: String::new() })
    }

    pub async fn list_albums(&self) -> Result<Vec<Album>> {
        Ok(sqlx::query_as("SELECT * FROM albums ORDER BY title COLLATE NOCASE")
            .fetch_all(&self.pool).await?)
    }

    pub async fn list_albums_by_artist(&self, artist_id: &str) -> Result<Vec<Album>> {
        Ok(sqlx::query_as(
            "SELECT * FROM albums WHERE artist_id = ? ORDER BY title COLLATE NOCASE"
        ).bind(artist_id).fetch_all(&self.pool).await?)
    }

    pub async fn list_genres(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT genre FROM tracks WHERE genre IS NOT NULL AND genre != '' ORDER BY genre COLLATE NOCASE"
        ).fetch_all(&self.pool).await?)
    }

    pub async fn get_tracks_by_genre(&self, genre: &str) -> Result<Vec<TrackRow>> {
        Ok(sqlx::query_as(
            "SELECT t.id, t.title, a.name as artist_name, al.title as album_title,
                    t.album_id, al.year as album_year, t.track_number, t.duration_secs,
                    t.file_path, t.codec, t.genre
             FROM tracks t
             LEFT JOIN artists a ON t.artist_id = a.id
             LEFT JOIN albums al ON t.album_id = al.id
             WHERE t.genre = ?
             ORDER BY a.name COLLATE NOCASE, al.title COLLATE NOCASE, t.track_number"
        ).bind(genre).fetch_all(&self.pool).await?)
    }

    pub async fn set_album_artwork(&self, album_id: &str, path: &str) -> Result<()> {
        sqlx::query("UPDATE albums SET artwork_path = ? WHERE id = ?")
            .bind(path).bind(album_id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn upsert_track(&self, t: &TrackInsert) -> Result<Track> {
        let existing: Option<Track> = sqlx::query_as(
            "SELECT * FROM tracks WHERE file_path = ? LIMIT 1"
        ).bind(&t.file_path).fetch_optional(&self.pool).await?;
        if let Some(existing) = existing {
            if existing.file_mtime == t.file_mtime { return Ok(existing); }
            sqlx::query(
                "UPDATE tracks SET title=?,artist_id=?,album_id=?,track_number=?,duration_secs=?,
                 file_size=?,file_mtime=?,codec=?,bitrate=?,genre=?,updated_at=datetime('now') WHERE id=?"
            ).bind(&t.title).bind(&t.artist_id).bind(&t.album_id).bind(t.track_number)
             .bind(t.duration_secs).bind(t.file_size).bind(t.file_mtime)
             .bind(&t.codec).bind(t.bitrate).bind(&t.genre).bind(&existing.id)
             .execute(&self.pool).await?;
            return Ok(existing);
        }
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO tracks(id,title,artist_id,album_id,track_number,disc_number,duration_secs,
             file_path,file_size,file_mtime,codec,bitrate,itunes_persistent_id,genre)
             VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)"
        ).bind(&id).bind(&t.title).bind(&t.artist_id).bind(&t.album_id)
         .bind(t.track_number).bind(t.disc_number).bind(t.duration_secs)
         .bind(&t.file_path).bind(t.file_size).bind(t.file_mtime)
         .bind(&t.codec).bind(t.bitrate).bind(&t.itunes_persistent_id)
         .bind(&t.genre)
         .execute(&self.pool).await?;
        Ok(Track {
            id, title: t.title.clone(), artist_id: t.artist_id.clone(),
            album_id: t.album_id.clone(), track_number: t.track_number,
            disc_number: t.disc_number, duration_secs: t.duration_secs,
            file_path: t.file_path.clone(), file_size: t.file_size,
            file_mtime: t.file_mtime, codec: t.codec.clone(),
            bitrate: t.bitrate, play_count: 0, rating: None,
            itunes_persistent_id: t.itunes_persistent_id.clone(),
            genre: t.genre.clone(),
            last_tagged_at: None,
            waveform_data: None,
            created_at: String::new(), updated_at: String::new(),
        })
    }

    pub async fn list_tracks(&self) -> Result<Vec<Track>> {
        Ok(sqlx::query_as("SELECT * FROM tracks ORDER BY title COLLATE NOCASE")
            .fetch_all(&self.pool).await?)
    }

    pub async fn list_tracks_with_metadata(&self) -> Result<Vec<TrackRow>> {
        Ok(sqlx::query_as(
            "SELECT t.id, t.title, a.name as artist_name, al.title as album_title, 
                    t.album_id, al.year as album_year, t.track_number, t.duration_secs, 
                    t.file_path, t.codec, t.genre
             FROM tracks t
             LEFT JOIN artists a ON t.artist_id = a.id
             LEFT JOIN albums al ON t.album_id = al.id
             ORDER BY t.title COLLATE NOCASE"
        ).fetch_all(&self.pool).await?)
    }

    pub async fn get_track(&self, id: &str) -> Result<Option<Track>> {
        Ok(sqlx::query_as("SELECT * FROM tracks WHERE id = ?")
            .bind(id).fetch_optional(&self.pool).await?)
    }

    pub async fn get_track_with_metadata(&self, id: &str) -> Result<Option<TrackRow>> {
        Ok(sqlx::query_as(
            "SELECT t.id, t.title, a.name as artist_name, al.title as album_title, 
                    t.album_id, al.year as album_year, t.track_number, t.duration_secs, 
                    t.file_path, t.codec, t.genre
             FROM tracks t
             LEFT JOIN artists a ON t.artist_id = a.id
             LEFT JOIN albums al ON t.album_id = al.id
             WHERE t.id = ?"
        ).bind(id).fetch_optional(&self.pool).await?)
    }

    pub async fn search_tracks(&self, q: &str) -> Result<Vec<TrackRow>> {
        let pattern = format!("%{}%", q);
        Ok(sqlx::query_as(
            "SELECT t.id, t.title, a.name as artist_name, al.title as album_title,
                    t.album_id, al.year as album_year, t.track_number, t.duration_secs,
                    t.file_path, t.codec, t.genre
             FROM tracks t
             LEFT JOIN artists a ON t.artist_id = a.id
             LEFT JOIN albums al ON t.album_id = al.id
             WHERE t.title LIKE ? OR t.file_path LIKE ?
                OR a.name LIKE ? OR al.title LIKE ?
             LIMIT 100"
        ).bind(&pattern).bind(&pattern).bind(&pattern).bind(&pattern)
          .fetch_all(&self.pool).await?)
    }

    pub async fn get_tracks_for_album(&self, album_id: &str) -> Result<Vec<Track>> {
        Ok(sqlx::query_as(
            "SELECT * FROM tracks WHERE album_id = ? ORDER BY disc_number, track_number"
        ).bind(album_id).fetch_all(&self.pool).await?)
    }

    pub async fn increment_play_count(&self, track_id: &str) -> Result<()> {
        sqlx::query("UPDATE tracks SET play_count = play_count + 1 WHERE id = ?")
            .bind(track_id).execute(&self.pool).await?;
        sqlx::query("INSERT INTO play_history(id, track_id) VALUES(?, ?)")
            .bind(Uuid::new_v4().to_string()).bind(track_id)
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn queue_list(&self) -> Result<Vec<QueueEntry>> {
        Ok(sqlx::query_as("SELECT * FROM queue_entries ORDER BY position")
            .fetch_all(&self.pool).await?)
    }

    pub async fn queue_list_with_meta(&self) -> Result<Vec<QueueEntryWithMeta>> {
        Ok(sqlx::query_as(
            "SELECT q.id, q.track_id, q.position, q.added_at,
                    t.title as track_title, a.name as track_artist
             FROM queue_entries q
             LEFT JOIN tracks t ON q.track_id = t.id
             LEFT JOIN artists a ON t.artist_id = a.id
             ORDER BY q.position"
        ).fetch_all(&self.pool).await?)
    }

    pub async fn queue_count(&self) -> Result<i64> {
        let count: Option<i64> = sqlx::query_scalar("SELECT COUNT(*) FROM queue_entries")
            .fetch_optional(&self.pool).await?;
        Ok(count.unwrap_or(0))
    }

    pub async fn queue_reorder(&self, entry_id: &str, new_position: i64) -> Result<()> {
        let current: Option<(i64,)> = sqlx::query_as(
            "SELECT position FROM queue_entries WHERE id = ?"
        ).bind(entry_id).fetch_optional(&self.pool).await?;
        
        let current_pos = match current {
            Some((pos,)) => pos,
            None => return Ok(()),
        };
        
        if current_pos == new_position {
            return Ok(());
        }
        
        let mut tx = self.pool.begin().await?;
        
        if new_position > current_pos {
            sqlx::query(
                "UPDATE queue_entries SET position = position - 1 
                 WHERE position > ? AND position <= ?"
            ).bind(current_pos).bind(new_position)
            .execute(&mut *tx).await?;
        } else {
            sqlx::query(
                "UPDATE queue_entries SET position = position + 1 
                 WHERE position >= ? AND position < ?"
            ).bind(new_position).bind(current_pos)
            .execute(&mut *tx).await?;
        }
        
        sqlx::query("UPDATE queue_entries SET position = ? WHERE id = ?")
            .bind(new_position).bind(entry_id)
            .execute(&mut *tx).await?;
        
        tx.commit().await?;
        Ok(())
    }

    pub async fn queue_normalize(&self) -> Result<()> {
        sqlx::query("
            UPDATE queue_entries
            SET position = (
                SELECT COUNT(*) FROM queue_entries q2
                WHERE q2.position < queue_entries.position
            ) * 1000
        ").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn queue_move_before(&self, entry_id: &str, target_id: &str) -> Result<()> {
        // Try up to 3 times (in case normalization is needed)
        for _ in 0..3 {
            // Get target position
            let target_pos: Option<i64> = sqlx::query_scalar(
                "SELECT position FROM queue_entries WHERE id = ?"
            ).bind(target_id).fetch_optional(&self.pool).await?;
            
            let target_pos = match target_pos {
                Some(pos) => pos,
                None => return Err(anyhow::anyhow!("Target entry not found")),
            };
            
            // Get position before target (if exists)
            let before_pos: Option<i64> = sqlx::query_scalar(
                "SELECT MAX(position) FROM queue_entries WHERE position < ?"
            ).bind(target_pos).fetch_optional(&self.pool).await?;
            
            // Calculate new position
            let new_pos = match before_pos {
                Some(bp) => {
                    // Check if gap is too small (< 10)
                    if (target_pos - bp).abs() <= 10 {
                        // Normalize and retry
                        self.queue_normalize().await?;
                        continue;
                    }
                    (bp + target_pos) / 2
                },
                None => {
                    // Inserting before first item - need to make room
                    if target_pos <= 10 {
                        self.queue_normalize().await?;
                        continue;
                    }
                    target_pos.saturating_sub(500)
                }
            };
            
            sqlx::query("UPDATE queue_entries SET position = ? WHERE id = ?")
                .bind(new_pos).bind(entry_id)
                .execute(&self.pool).await?;
            
            return Ok(());
        }
        Err(anyhow::anyhow!("Failed to move item after normalization"))
    }

    pub async fn queue_move_after(&self, entry_id: &str, target_id: &str) -> Result<()> {
        // Try up to 3 times (in case normalization is needed)
        for _ in 0..3 {
            // Get target position
            let target_pos: Option<i64> = sqlx::query_scalar(
                "SELECT position FROM queue_entries WHERE id = ?"
            ).bind(target_id).fetch_optional(&self.pool).await?;
            
            let target_pos = match target_pos {
                Some(pos) => pos,
                None => return Err(anyhow::anyhow!("Target entry not found")),
            };
            
            // Get position after target (if exists)
            let after_pos: Option<i64> = sqlx::query_scalar(
                "SELECT MIN(position) FROM queue_entries WHERE position > ?"
            ).bind(target_pos).fetch_optional(&self.pool).await?;
            
            // Calculate new position
            let new_pos = match after_pos {
                Some(ap) => {
                    // Check if gap is too small (< 10)
                    if (ap - target_pos).abs() <= 10 {
                        // Normalize and retry
                        self.queue_normalize().await?;
                        continue;
                    }
                    (target_pos + ap) / 2
                },
                None => {
                    // Appending to end - just add 500 for room
                    target_pos.saturating_add(500)
                }
            };
            
            sqlx::query("UPDATE queue_entries SET position = ? WHERE id = ?")
                .bind(new_pos).bind(entry_id)
                .execute(&self.pool).await?;
            
            return Ok(());
        }
        Err(anyhow::anyhow!("Failed to move item after normalization"))
    }

    pub async fn get_similar_tracks(&self, track_id: &str, limit: i64) -> Result<Vec<TrackRow>> {
        Ok(sqlx::query_as(
            "WITH seed AS (
                SELECT artist_id, album_id, genre FROM tracks WHERE id = ?
            )
            SELECT t.id, t.title, a.name as artist_name, al.title as album_title,
                   t.album_id, al.year as album_year, t.track_number, t.duration_secs,
                   t.file_path, t.codec, t.genre
            FROM tracks t
            LEFT JOIN artists a ON t.artist_id = a.id
            LEFT JOIN albums al ON t.album_id = al.id
            CROSS JOIN seed s
            WHERE t.id != ?
            ORDER BY 
                CASE WHEN t.genre = s.genre AND t.genre IS NOT NULL THEN 3 ELSE 0 END
                + CASE WHEN t.artist_id = s.artist_id THEN 2 ELSE 0 END
                + CASE WHEN t.album_id = s.album_id THEN 1 ELSE 0 END
                DESC,
                RANDOM()
            LIMIT ?"
        ).bind(track_id).bind(track_id).bind(limit)
        .fetch_all(&self.pool).await?)
    }

    pub async fn queue_add(&self, track_id: &str) -> Result<QueueEntry> {
        let max_pos: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(position) FROM queue_entries"
        ).fetch_one(&self.pool).await?;
        let pos = max_pos.unwrap_or(0) + 1000;
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO queue_entries(id, track_id, position) VALUES(?, ?, ?)")
            .bind(&id).bind(track_id).bind(pos)
            .execute(&self.pool).await?;
        Ok(QueueEntry { id, track_id: track_id.to_string(), position: pos, added_at: String::new() })
    }

    pub async fn queue_remove(&self, entry_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM queue_entries WHERE id = ?")
            .bind(entry_id).execute(&self.pool).await?;
        self.queue_normalize().await?;
        Ok(())
    }

    pub async fn queue_clear(&self) -> Result<()> {
        sqlx::query("DELETE FROM queue_entries").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn queue_pop_first(&self) -> Result<Option<QueueEntry>> {
        let entry: Option<QueueEntry> = sqlx::query_as(
            "SELECT * FROM queue_entries ORDER BY position LIMIT 1"
        ).fetch_optional(&self.pool).await?;
        if let Some(ref e) = entry {
            sqlx::query("DELETE FROM queue_entries WHERE id = ?")
                .bind(&e.id).execute(&self.pool).await?;
            self.queue_normalize().await?;
        }
        Ok(entry)
    }

    pub async fn list_sources(&self) -> Result<Vec<LibrarySource>> {
        Ok(sqlx::query_as("SELECT * FROM library_sources")
            .fetch_all(&self.pool).await?)
    }

    pub async fn list_sources_with_stats(&self) -> Result<Vec<LibrarySourceStats>> {
        Ok(sqlx::query_as(
            "SELECT s.id, s.path, s.enabled, s.last_scanned, 
                    (SELECT COUNT(*) FROM tracks t WHERE t.file_path LIKE s.path || '%') as track_count
             FROM library_sources s
             ORDER BY s.path"
        ).fetch_all(&self.pool).await?)
    }

    pub async fn add_source(&self, path: &str) -> Result<LibrarySource> {
        let existing: Option<LibrarySource> = sqlx::query_as(
            "SELECT * FROM library_sources WHERE path = ?"
        ).bind(path).fetch_optional(&self.pool).await?;
        
        if let Some(src) = existing {
            return Ok(src);
        }
        
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO library_sources(id, path) VALUES(?, ?)")
            .bind(&id).bind(path).execute(&self.pool).await?;
        Ok(LibrarySource { id, path: path.to_string(), enabled: 1, last_scanned: None })
    }

    pub async fn remove_source(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM library_sources WHERE id = ?")
            .bind(id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn touch_source_scan(&self, path: &str) -> Result<()> {
        sqlx::query("UPDATE library_sources SET last_scanned = datetime('now') WHERE path = ?")
            .bind(path).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let val: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
            .bind(key).fetch_optional(&self.pool).await?;
        Ok(val.map(|v| v.0))
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query("INSERT OR REPLACE INTO settings(key, value) VALUES(?, ?)")
            .bind(key).bind(value).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn list_playlists(&self) -> Result<Vec<Playlist>> {
        Ok(sqlx::query_as("SELECT * FROM playlists ORDER BY name COLLATE NOCASE")
            .fetch_all(&self.pool).await?)
    }

    pub async fn get_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        Ok(sqlx::query_as(
            "SELECT t.* FROM tracks t
             JOIN playlist_tracks pt ON pt.track_id = t.id
             WHERE pt.playlist_id = ? ORDER BY pt.position"
        ).bind(playlist_id).fetch_all(&self.pool).await?)
    }

    pub async fn upsert_playlist(&self, name: &str, source: &str, itunes_id: Option<&str>) -> Result<Playlist> {
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT OR REPLACE INTO playlists(id, name, source, itunes_id) VALUES(?, ?, ?, ?)")
            .bind(&id).bind(name).bind(source).bind(itunes_id)
            .execute(&self.pool).await?;
        Ok(Playlist { id, name: name.to_string(), source: source.to_string(),
            itunes_id: itunes_id.map(String::from), created_at: String::new() })
    }

    pub async fn add_playlist_track(&self, playlist_id: &str, track_id: &str, pos: i64) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO playlist_tracks(playlist_id, track_id, position) VALUES(?, ?, ?)"
        ).bind(playlist_id).bind(track_id).bind(pos).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_user_by_username(&self, username: &str) -> Result<Option<User>> {
        Ok(sqlx::query_as("SELECT * FROM users WHERE username = ?")
            .bind(username).fetch_optional(&self.pool).await?)
    }

    pub async fn create_user(&self, username: &str, password_hash: &str) -> Result<User> {
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO users(id, username, password_hash) VALUES(?, ?, ?)")
            .bind(&id).bind(username).bind(password_hash)
            .execute(&self.pool).await?;
        Ok(User { id, username: username.to_string(), password_hash: password_hash.to_string(), created_at: String::new() })
    }

    pub async fn user_count(&self) -> Result<i64> {
        let count: Option<i64> = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_optional(&self.pool).await?;
        Ok(count.unwrap_or(0))
    }

    pub async fn create_session(&self, user_id: &str) -> Result<String> {
        let token = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO sessions(token, user_id) VALUES(?, ?)")
            .bind(&token).bind(user_id)
            .execute(&self.pool).await?;
        Ok(token)
    }

    pub async fn get_session(&self, token: &str) -> Result<Option<Session>> {
        Ok(sqlx::query_as("SELECT * FROM sessions WHERE token = ?")
            .bind(token).fetch_optional(&self.pool).await?)
    }

    pub async fn delete_session(&self, token: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(token).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_artist_name(&self, id: &str) -> Result<String> {
        let name: Option<(String,)> = sqlx::query_as(
            "SELECT name FROM artists WHERE id = ?"
        ).bind(id).fetch_optional(&self.pool).await?;
        Ok(name.map(|n| n.0).unwrap_or_default())
    }

    pub async fn mark_track_tagged(&self, track_id: &str) -> Result<()> {
        sqlx::query("UPDATE tracks SET last_tagged_at = datetime('now') WHERE id = ?")
            .bind(track_id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_album(&self, id: &str) -> Result<Option<Album>> {
        Ok(sqlx::query_as("SELECT * FROM albums WHERE id = ?")
            .bind(id).fetch_optional(&self.pool).await?)
    }

    pub async fn get_waveform(&self, track_id: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT waveform_data FROM tracks WHERE id = ?")
            .bind(track_id)
            .fetch_optional(&self.pool).await?)
    }

    pub async fn save_waveform(&self, track_id: &str, waveform_json: &str) -> Result<()> {
        sqlx::query("UPDATE tracks SET waveform_data = ? WHERE id = ?")
            .bind(waveform_json).bind(track_id)
            .execute(&self.pool).await?;
        Ok(())
    }
}
