use crate::db::{queries::TrackInsert, Database};
use crate::events::{AppEvent, EventBus};
use anyhow::{bail, Result};
use lofty::{
    Accessor, AudioFile, ItemKey, MimeType, Picture, PictureType, TaggedFileExt,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{debug, info, warn};

const MB_USER_AGENT: &str = "Jukebox/0.1 (auto-tagger)";
const MB_BASE: &str = "https://musicbrainz.org/ws/2";
const MIN_CONFIDENCE_THRESHOLD: f64 = 0.60;
const TAG_FRESHNESS_DAYS: i64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagResult {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<i64>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub genre: Option<String>,
    pub album_artist: Option<String>,
    pub recording_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub cover_art_url: Option<String>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagChanges {
    pub updated_fields: Vec<String>,
    pub skipped_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoTagFailure {
    pub file_path: String,
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct TagBackup {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub genre: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MbArtist {
    name: String,
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MbRecording {
    id: String,
    title: String,
    score: Option<i64>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<MbArtistCredit>,
    releases: Option<Vec<MbRelease>>,
    length: Option<i64>,
    disambiguation: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MbArtistCredit {
    name: String,
    artist: Option<MbArtist>,
}

#[derive(Debug, Deserialize)]
struct MbRelease {
    id: String,
    title: String,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<MbArtistCredit>,
    media: Option<Vec<MbMedia>>,
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MbMedia {
    tracks: Option<Vec<MbTrack>>,
    position: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct MbTrack {
    id: Option<String>,
    title: String,
    number: Option<String>,
    position: Option<u32>,
    recording: Option<MbRecordingRef>,
}

#[derive(Debug, Deserialize)]
struct MbRecordingRef {
    id: String,
}

#[derive(Debug, Deserialize)]
struct MbSearch {
    recordings: Option<Vec<MbRecording>>,
}

#[derive(Debug, Deserialize)]
struct MbTagList {
    tags: Option<Vec<MbTag>>,
}

#[derive(Debug, Deserialize)]
struct MbTag {
    name: String,
    count: Option<i64>,
}

static LAST_REQUEST: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

fn rate_limit() {
    let mut last = LAST_REQUEST.lock().unwrap();
    if let Some(t) = *last {
        let elapsed = t.elapsed();
        if elapsed < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_secs(1) - elapsed);
        }
    }
    *last = Some(std::time::Instant::now());
}

fn mb_client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .user_agent(MB_USER_AGENT)
        .timeout(Duration::from_secs(15))
        .build()?)
}

fn fuzzy_similarity(a: &str, b: &str) -> f64 {
    let a = a.to_lowercase().trim().to_string();
    let b = b.to_lowercase().trim().to_string();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    let match_distance = (max_len / 2).max(1);
    let mut a_matches = vec![false; a_chars.len()];
    let mut b_matches = vec![false; b_chars.len()];
    let mut matches = 0usize;
    for (i, ca) in a_chars.iter().enumerate() {
        let start = if i > match_distance { i - match_distance } else { 0 };
        let end = (i + match_distance + 1).min(b_chars.len());
        for (j, cb) in b_chars[start..end].iter().enumerate() {
            let bj = start + j;
            if !b_matches[bj] && ca == cb {
                a_matches[i] = true;
                b_matches[bj] = true;
                matches += 1;
                break;
            }
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let mut transpositions = 0usize;
    let mut k = 0usize;
    for (i, &m) in a_matches.iter().enumerate() {
        if !m {
            continue;
        }
        while !b_matches[k] {
            k += 1;
        }
        if a_chars[i] != b_chars[k] {
            transpositions += 1;
        }
        k += 1;
    }
    let m = matches as f64;
    let m_a = m / a_chars.len() as f64;
    let m_b = m / b_chars.len() as f64;
    let t = transpositions as f64 / 2.0;
    (m_a + m_b + (m - t) / m) / 3.0
}

fn clean_search_term(raw: &str) -> String {
    let mut s = raw.trim().to_string();

    let paren_patterns = &['(', '[', '{'];
    for &p in paren_patterns {
        if let Some(pos) = s.find(p) {
            if let Some(close) = match p {
                '(' => s[pos..].find(')'),
                '[' => s[pos..].find(']'),
                '{' => s[pos..].find('}'),
                _ => None,
            } {
                let end = pos + close + 1;
                let candidate = format!("{} {}", s[..pos].trim(), s[end..].trim());
                if candidate.len() >= 3 {
                    s = candidate.trim().to_string();
                    break;
                }
            }
        }
    }

    s = strip_leading_track_number(&s);

    let mut result = s.trim().to_string();
    while let Some(pos) = result.find("(feat.") {
        if let Some(end) = result[pos..].find(')') {
            let candidate = format!("{} {}", result[..pos].trim(), result[pos + end + 1..].trim());
            if candidate.len() >= 3 {
                result = candidate.trim().to_string();
            } else {
                break;
            }
        } else {
            break;
        }
    }

    while let Some(pos) = result.find("[feat.") {
        if let Some(end) = result[pos..].find(']') {
            let candidate = format!("{} {}", result[..pos].trim(), result[pos + end + 1..].trim());
            if candidate.len() >= 3 {
                result = candidate.trim().to_string();
            } else {
                break;
            }
        } else {
            break;
        }
    }

    result.trim().to_string()
}

fn strip_leading_track_number(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }

    if i == 0 || i > 3 {
        return s.to_string();
    }

    let rest = &s[i..];

    let rest = if rest.starts_with(" - ") || rest.starts_with("- ") {
        rest[3..].trim()
    } else if rest.starts_with('-') || rest.starts_with('.') || rest.starts_with(") ") {
        rest[2..].trim()
    } else {
        rest.trim()
    };

    let rest_lower = rest.to_lowercase();
    if rest_lower.starts_with("cd") || rest_lower.starts_with("disc") || rest_lower.starts_with("track") {
        let sub = strip_leading_track_number(rest);
        return sub;
    }

    rest.to_string()
}

fn build_tag_result(rec: &MbRecording, client: &reqwest::blocking::Client) -> TagResult {
    let release = rec.releases.as_ref().and_then(|r| r.first());
    let artist_name = rec
        .artist_credit
        .first()
        .map(|ac| ac.name.clone())
        .or_else(|| {
            rec.artist_credit
                .first()
                .and_then(|ac| ac.artist.as_ref().map(|a| a.name.clone()))
        });

    let mut result = TagResult {
        title: Some(rec.title.clone()),
        artist: artist_name,
        album: release.map(|r| r.title.clone()),
        year: release
            .and_then(|r| r.date.as_ref())
            .and_then(|d| d.get(..4).and_then(|y| y.parse::<i64>().ok())),
        track_number: None,
        disc_number: None,
        genre: None,
        album_artist: None,
        recording_mbid: Some(rec.id.clone()),
        release_mbid: release.map(|r| r.id.clone()),
        cover_art_url: None,
        confidence: None,
    };

    if let Some(rel) = release {
        result.album_artist = rel
            .artist_credit
            .first()
            .map(|ac| ac.name.clone())
            .or_else(|| {
                rel.artist_credit
                    .first()
                    .and_then(|ac| ac.artist.as_ref().map(|a| a.name.clone()))
            });

        if let Some(media_list) = &rel.media {
            for (mi, media) in media_list.iter().enumerate() {
                if let Some(tracks) = &media.tracks {
                    let rec_id = &rec.id;
                    for track in tracks {
                        if track.recording.as_ref().map(|r| &r.id) == Some(rec_id) {
                            result.track_number = Some(track.position.map(|p| p as i64)
                                .unwrap_or_else(|| {
                                    track.number.as_ref().and_then(|n| n.parse::<i64>().ok()).unwrap_or(0)
                                }));
                            result.disc_number = Some(mi as i64 + 1);
                            break;
                        }
                    }
                }
            }
        }

        let genre = fetch_release_genres(client, &rel.id).unwrap_or(None);
        result.genre = genre;
    }

    if let Some(ref release_mbid) = result.release_mbid {
        result.cover_art_url =
            Some(format!(
                "https://coverartarchive.org/release/{}/front",
                release_mbid
            ));
    }

    result
}

fn compute_confidence(
    mb_score: Option<i64>,
    search_artist: &str,
    result_artist: Option<&str>,
    result_title: Option<&str>,
    search_term: &str,
) -> f64 {
    let score = mb_score.unwrap_or(0) as f64;
    let mb_weight = if score > 0.0 { 0.3 } else { 0.0 };
    let normalized_score = (score / 100.0).min(1.0);

    let artist_sim = match result_artist {
        Some(a) => fuzzy_similarity(search_artist, a),
        None => 0.0,
    };

    let title_sim = match result_title {
        Some(t) => fuzzy_similarity(search_term, t),
        None => 0.0,
    };

    mb_weight * normalized_score
        + 0.35 * artist_sim
        + 0.35 * title_sim
}

pub fn search_musicbrainz(artist: &str, title: &str) -> Result<Vec<TagResult>> {
    let cleaned_title = clean_search_term(title);
    let client = mb_client()?;

    let search_term = if !cleaned_title.is_empty() {
        cleaned_title.as_str()
    } else {
        title
    };

    let queries: Vec<(String, String)> = vec![
        (
            "primary".to_string(),
            format!(r#"artist:"{}" AND recording:"{}""#, artist, search_term),
        ),
        (
            "title_only".to_string(),
            format!(r#"recording:"{}""#, search_term),
        ),
    ];

    let mut all_results: Vec<TagResult> = Vec::new();

    for (label, q) in &queries {
        if label == "title_only" && !all_results.is_empty() {
            break;
        }
        let url = format!(
            "{}/recording/?query={}&fmt=json&limit=5",
            MB_BASE,
            urlencoding(&q)
        );

        rate_limit();
        debug!("MB search [{}]: {}", label, url);
        let resp = match client.get(&url).send() {
            Ok(r) => match r.json::<MbSearch>() {
                Ok(mb) => mb,
                Err(e) => {
                    warn!("MB search [{}] parse error: {}", label, e);
                    continue;
                }
            },
            Err(e) => {
                warn!("MB search [{}] request error: {}", label, e);
                continue;
            }
        };
        let recordings = resp.recordings.unwrap_or_default();

        if recordings.is_empty() {
            if label == "title_only" && !artist.is_empty() {
                let fallback_url = format!(
                    "{}/recording/?query=artist:\"{}\"&fmt=json&limit=5",
                    MB_BASE,
                    urlencoding(artist)
                );
                rate_limit();
                debug!("MB search [artist_fallback]: {}", fallback_url);
                if let Ok(fb_resp) = client
                    .get(&fallback_url)
                    .send()
                    .and_then(|r| r.json::<MbSearch>())
                {
                    if let Some(fb_recs) = fb_resp.recordings {
                        for rec in &fb_recs {
                            let mut result = build_tag_result(rec, &client);
                            result.confidence = Some(compute_confidence(
                                rec.score,
                                artist,
                                result.artist.as_deref(),
                                result.title.as_deref(),
                                search_term,
                            ));
                            all_results.push(result);
                        }
                    }
                }
            }
            continue;
        }

        for rec in &recordings {
            let mut result = build_tag_result(rec, &client);
            result.confidence = Some(compute_confidence(
                rec.score,
                artist,
                result.artist.as_deref(),
                result.title.as_deref(),
                search_term,
            ));
            all_results.push(result);
        }

        let has_good_match = all_results.iter().any(|r| {
            r.confidence.unwrap_or(0.0) >= MIN_CONFIDENCE_THRESHOLD
        });
        if has_good_match {
            break;
        }
    }

    all_results.sort_by(|a, b| {
        b.confidence
            .unwrap_or(0.0)
            .partial_cmp(&a.confidence.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(all_results)
}

fn fetch_release_genres(client: &reqwest::blocking::Client, release_mbid: &str) -> Result<Option<String>> {
    let url = format!(
        "{}/release/{}?inc=tags&fmt=json",
        MB_BASE, release_mbid
    );

    rate_limit();
    let resp: Option<MbTagList> = client.get(&url)
        .send()
        .ok()
        .and_then(|r| r.json().ok());

    if let Some(tag_list) = resp {
        if let Some(tags) = tag_list.tags {
            let top = tags
                .into_iter()
                .filter(|t| t.count.unwrap_or(0) > 0)
                .map(|t| t.name)
                .take(2)
                .collect::<Vec<_>>()
                .join(", ");
            if !top.is_empty() {
                return Ok(Some(top));
            }
        }
    }
    Ok(None)
}

pub fn download_cover_art(url: &str) -> Result<Vec<u8>> {
    let client = mb_client()?;
    rate_limit();
    let resp = client.get(url)
        .header("Accept", "image/jpeg")
        .send()?;
    if !resp.status().is_success() {
        bail!("Cover art not found (status: {})", resp.status());
    }
    Ok(resp.bytes()?.to_vec())
}

fn urlencoding(s: &str) -> String {
    s.replace(' ', "+")
        .replace('"', "%22")
        .replace(':', "%3A")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('\'', "%27")
}

fn read_existing_tag_value(tag: &lofty::Tag, key: &ItemKey) -> Option<String> {
    tag.get_string(key).map(String::from)
}

fn backup_tags_to_sidecar(file_path: &str) -> Result<()> {
    let tagged = lofty::read_from_path(file_path)?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let backup = TagBackup {
        title: tag.and_then(|t| t.get_string(&ItemKey::TrackTitle).map(String::from)),
        artist: tag.and_then(|t| t.get_string(&ItemKey::TrackArtist).map(String::from)),
        album: tag.and_then(|t| t.get_string(&ItemKey::AlbumTitle).map(String::from)),
        album_artist: tag.and_then(|t| t.get_string(&ItemKey::AlbumArtist).map(String::from)),
        year: tag.and_then(|t| t.get_string(&ItemKey::Year).map(String::from)),
        track_number: tag.and_then(|t| t.track()),
        disc_number: tag.and_then(|t| t.disk()),
        genre: tag.and_then(|t| t.get_string(&ItemKey::Genre).map(String::from)),
    };

    let backup_path = format!("{}.jukebox_backup.json", file_path);
    let json = serde_json::to_string_pretty(&backup)?;
    std::fs::write(&backup_path, json)?;
    debug!("Backup saved to {}", backup_path);
    Ok(())
}

fn write_tags_to_file(
    path: &str,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
    album_artist: Option<&str>,
    year: Option<i64>,
    track_number: Option<i64>,
    disc_number: Option<i64>,
    genre: Option<&str>,
    cover_data: Option<&[u8]>,
    backup: bool,
) -> Result<TagChanges> {
    if backup {
        if let Err(e) = backup_tags_to_sidecar(path) {
            warn!("Failed to create backup for {}: {}", path, e);
        }
    }

    let mut tagged = lofty::read_from_path(path)?;
    let tag_type = tagged.primary_tag_type();

    let existing_title = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::TrackTitle));
    let existing_artist = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::TrackArtist));
    let existing_album = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::AlbumTitle));
    let existing_album_artist = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::AlbumArtist));
    let existing_year = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::Year));
    let existing_track = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| et.track());
    let existing_disc = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| et.disk());
    let existing_genre = tagged.primary_tag().or_else(|| tagged.first_tag())
        .and_then(|et| read_existing_tag_value(et, &ItemKey::Genre));

    let mut updated_fields = Vec::new();
    let mut skipped_fields = Vec::new();

    let tag: &mut lofty::Tag = if let Some(t) = tagged.primary_tag_mut() {
        t
    } else if let Some(t) = tagged.first_tag_mut() {
        t
    } else {
        let new_tag = lofty::Tag::new(tag_type);
        tagged.insert_tag(new_tag);
        tagged.first_tag_mut().unwrap()
    };

    if let Some(t) = title {
        let new_val = t.to_string();
        if existing_title.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::TrackTitle, new_val);
            updated_fields.push("title".to_string());
        } else {
            skipped_fields.push("title".to_string());
        }
    }
    if let Some(a) = artist {
        let new_val = a.to_string();
        if existing_artist.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::TrackArtist, new_val);
            updated_fields.push("artist".to_string());
        } else {
            skipped_fields.push("artist".to_string());
        }
    }
    if let Some(al) = album {
        let new_val = al.to_string();
        if existing_album.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::AlbumTitle, new_val);
            updated_fields.push("album".to_string());
        } else {
            skipped_fields.push("album".to_string());
        }
    }
    if let Some(aa) = album_artist {
        let new_val = aa.to_string();
        if existing_album_artist.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::AlbumArtist, new_val);
            updated_fields.push("album_artist".to_string());
        } else {
            skipped_fields.push("album_artist".to_string());
        }
    }
    if let Some(y) = year {
        let new_val = y.to_string();
        if existing_year.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::Year, new_val);
            updated_fields.push("year".to_string());
        } else {
            skipped_fields.push("year".to_string());
        }
    }
    if let Some(tn) = track_number {
        if existing_track != Some(tn as u32) {
            tag.set_track(tn as u32);
            updated_fields.push("track_number".to_string());
        } else {
            skipped_fields.push("track_number".to_string());
        }
    }
    if let Some(dn) = disc_number {
        if existing_disc != Some(dn as u32) {
            tag.set_disk(dn as u32);
            updated_fields.push("disc_number".to_string());
        } else {
            skipped_fields.push("disc_number".to_string());
        }
    }
    if let Some(g) = genre {
        let new_val = g.to_string();
        if existing_genre.as_ref() != Some(&new_val) {
            tag.insert_text(ItemKey::Genre, new_val);
            updated_fields.push("genre".to_string());
        } else {
            skipped_fields.push("genre".to_string());
        }
    }
    if let Some(data) = cover_data {
        let picture = Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Jpeg),
            Some("Front Cover".to_string()),
            data.to_vec(),
        );
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(picture);
        updated_fields.push("cover_art".to_string());
    }

    tagged.save_to_path(path)?;
    debug!(
        "Tags written to {}: updated {:?}, skipped {:?}",
        path, updated_fields, skipped_fields
    );
    Ok(TagChanges {
        updated_fields,
        skipped_fields,
    })
}

pub async fn auto_tag_track(
    db: &Database,
    track_id: &str,
    events: &EventBus,
    selected_result_index: Option<usize>,
) -> Result<TagResult> {
    let track = db.get_track(track_id).await?.ok_or_else(|| {
        anyhow::anyhow!("Track not found")
    })?;

    let artist = match &track.artist_id {
        Some(aid) => db.get_artist_name(aid).await.unwrap_or_default(),
        None => String::new(),
    };

    let search_title = if track.title.is_empty() {
        std::path::Path::new(&track.file_path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    } else {
        track.title.clone()
    };

    let file_path = track.file_path.clone();
    let search_artist = artist.clone();
    let search_term = clean_search_term(&search_title);

    let blocking_result = tokio::task::spawn_blocking(
        move || -> Result<(TagResult, TagChanges, i64, Option<i64>, Option<Vec<u8>>)> {
            let candidates = search_musicbrainz(&search_artist, &search_title)?;

            let result = if let Some(idx) = selected_result_index {
                candidates
                    .get(idx)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Selected index out of range"))?
            } else {
                let first = candidates.first();
                match first {
                    Some(c) => {
                        let conf = c.confidence.unwrap_or(0.0);
                        if conf < MIN_CONFIDENCE_THRESHOLD {
                            bail!(
                                "Confidence too low ({:.2}), best match: '{}' by '{}'",
                                conf,
                                c.title.as_deref().unwrap_or("?"),
                                c.artist.as_deref().unwrap_or("?")
                            );
                        }
                        if conf < 0.80 {
                            info!(
                                "Marginal confidence ({:.2}) for '{}' by '{}'",
                                conf,
                                c.title.as_deref().unwrap_or("?"),
                                c.artist.as_deref().unwrap_or("?")
                            );
                        }
                        c.clone()
                    }
                    None => bail!("No candidates found for '{}' by '{}'", search_term, search_artist),
                }
            };

            let mut cover_data: Option<Vec<u8>> = None;
            if let Some(ref url) = result.cover_art_url {
                match download_cover_art(url) {
                    Ok(data) => cover_data = Some(data),
                    Err(e) => warn!("Failed to download cover art: {}", e),
                }
            }

            let changes = write_tags_to_file(
                &file_path,
                result.title.as_deref(),
                result.artist.as_deref(),
                result.album.as_deref(),
                result.album_artist.as_deref(),
                result.year,
                result.track_number,
                result.disc_number,
                result.genre.as_deref(),
                cover_data.as_deref(),
                true,
            )?;

            let meta = std::fs::metadata(&file_path)?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            let size = meta.len() as i64;

            Ok((result, changes, size, mtime, cover_data))
        },
    )
    .await??;

    let (result, _changes, size, mtime, cover_data) = blocking_result;

    let artist_id = match &result.artist {
        Some(a) => db.upsert_artist(a).await.ok().map(|art| art.id),
        None => None,
    };

    let album = if let Some(ref album_title) = result.album {
        let title = album_title.clone();
        let aid = artist_id.clone();
        let yr = result.year;
        let album = db.upsert_album(&title, aid.as_deref(), yr).await.ok();

        if let Some(ref album) = album {
            if cover_data.is_some() {
                let data_dir = dirs::data_local_dir()
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join("jukebox")
                    .join("artwork");
                let _ = std::fs::create_dir_all(&data_dir);
                let art_path = data_dir.join(format!("{}.jpg", album.id));
                if let Some(ref cdata) = cover_data {
                    let _ = std::fs::write(&art_path, cdata);
                    let _ = db.set_album_artwork(&album.id, &art_path.to_string_lossy()).await;
                }
            }
        }
        album.map(|a| a.id)
    } else {
        None
    };

    db.upsert_track(&TrackInsert {
        title: result.title.clone().unwrap_or(track.title),
        artist_id,
        album_id: album,
        track_number: result.track_number,
        disc_number: result.disc_number,
        duration_secs: track.duration_secs,
        file_path: track.file_path.clone(),
        file_size: Some(size),
        file_mtime: mtime,
        codec: track.codec,
        bitrate: track.bitrate,
        itunes_persistent_id: track.itunes_persistent_id,
        genre: result.genre.clone(),
    })
    .await?;

    let _ = db.mark_track_tagged(&track.id).await;

    events.publish(AppEvent::LibraryUpdated);
    Ok(result)
}

pub async fn search_track_candidates(track_id: &str, db: &Database) -> Result<Vec<TagResult>> {
    let track = db.get_track(track_id).await?.ok_or_else(|| {
        anyhow::anyhow!("Track not found")
    })?;

    let artist = match &track.artist_id {
        Some(aid) => db.get_artist_name(aid).await.unwrap_or_default(),
        None => String::new(),
    };

    let search_title = if track.title.is_empty() {
        std::path::Path::new(&track.file_path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    } else {
        track.title.clone()
    };

    tokio::task::spawn_blocking(move || search_musicbrainz(&artist, &search_title)).await?
}

pub async fn auto_tag_album(db: &Database, album_id: &str, events: &EventBus) -> Result<Vec<AutoTagFailure>> {
    let tracks = db.get_tracks_for_album(album_id).await?;
    if tracks.is_empty() {
        bail!("No tracks in album");
    }

    let first = &tracks[0];
    let artist = match &first.artist_id {
        Some(aid) => db.get_artist_name(aid).await.unwrap_or_default(),
        None => String::new(),
    };

    let search_title = if first.title.is_empty() {
        std::path::Path::new(&first.file_path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    } else {
        first.title.clone()
    };

    let blocking_result = tokio::task::spawn_blocking(move || -> Result<Option<Vec<u8>>> {
        let candidates = search_musicbrainz(&artist, &search_title)?;
        let first_candidate = match candidates.first() {
            Some(c) => {
                let conf = c.confidence.unwrap_or(0.0);
                if conf < MIN_CONFIDENCE_THRESHOLD {
                    warn!(
                        "Album auto-tag: confidence too low ({:.2}) for '{}'",
                        conf,
                        c.title.as_deref().unwrap_or("?")
                    );
                    return Ok(None);
                }
                c
            }
            None => return Ok(None),
        };

        if let Some(ref url) = first_candidate.cover_art_url {
            match download_cover_art(url) {
                Ok(data) => return Ok(Some(data)),
                Err(e) => warn!("Album art download failed: {}", e),
            }
        }
        Ok(None)
    })
    .await??;

    if let Some(cover_data) = blocking_result {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("jukebox")
            .join("artwork");
        let _ = std::fs::create_dir_all(&data_dir);
        let art_path = data_dir.join(format!("{}.jpg", album_id));
        let art_path_clone = art_path.clone();
        tokio::task::spawn_blocking(move || std::fs::write(&art_path_clone, cover_data)).await??;
        db.set_album_artwork(album_id, &art_path.to_string_lossy()).await?;
    }

    let mut failures: Vec<AutoTagFailure> = Vec::new();
    for track in &tracks {
        if let Err(e) = auto_tag_track(db, &track.id, events, None).await {
            failures.push(AutoTagFailure {
                file_path: track.file_path.clone(),
                reason: e.to_string(),
            });
        }
    }

    Ok(failures)
}

pub async fn auto_tag_missing(
    db: &Database,
    events: &EventBus,
    force: bool,
) -> Result<(usize, usize, Vec<AutoTagFailure>)> {
    let tracks = db.list_tracks().await?;
    let mut tagged = 0usize;
    let mut total = 0usize;
    let mut failures: Vec<AutoTagFailure> = Vec::new();
    let now = chrono::Utc::now();

    for track in &tracks {
        let needs_tag = track.genre.is_none() || track.title.is_empty();
        let has_artist = track.artist_id.is_some();

        let is_stale = if !force {
            match &track.last_tagged_at {
                Some(lt) => {
                    if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(lt, "%Y-%m-%d %H:%M:%S") {
                        let tagged_at = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(parsed, chrono::Utc);
                        (now - tagged_at).num_days() >= TAG_FRESHNESS_DAYS
                    } else {
                        true
                    }
                }
                None => true,
            }
        } else {
            true
        };

        if needs_tag && has_artist && is_stale {
            total += 1;
            match auto_tag_track(db, &track.id, events, None).await {
                Ok(_) => tagged += 1,
                Err(e) => {
                    warn!("Auto-tag failed for {}: {}", track.file_path, e);
                    failures.push(AutoTagFailure {
                        file_path: track.file_path.clone(),
                        reason: e.to_string(),
                    });
                }
            }
        } else if track.artist_id.is_some() && is_stale {
            if let Some(ref aid) = &track.album_id {
                let album = db.get_album(aid).await.ok().and_then(|a| a);
                if let Some(album) = album {
                    if album.artwork_path.is_none() {
                        total += 1;
                        match auto_tag_album(db, &album.id, events).await {
                            Ok(mut album_failures) => {
                                tagged += 1;
                                failures.append(&mut album_failures);
                            }
                            Err(e) => {
                                warn!("Album art fetch failed for {}: {}", album.title, e);
                                failures.push(AutoTagFailure {
                                    file_path: format!("Album: {}", album.title),
                                    reason: e.to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((tagged, total, failures))
}
