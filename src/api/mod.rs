pub mod library;
pub mod player_api;
pub mod queue_api;
pub mod scan_api;
pub mod settings_api;
pub mod ws;
pub mod audio_api;
pub mod radio_api;
pub mod auth;
pub mod tagger_api;
pub mod waveform_api;

use axum::{Router, routing::{get, post, put, delete}};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/library/artists", get(library::list_artists))
        .route("/library/albums", get(library::list_albums))
        .route("/library/albums/:id/tracks", get(library::album_tracks))
        .route("/library/tracks", get(library::list_tracks))
        .route("/library/tracks/full", get(library::list_tracks_full))
        .route("/sources/stats", get(scan_api::list_sources_stats))
        .route("/library/search", get(library::search))
        .route("/library/playlists", get(library::list_playlists))
        .route("/library/playlists/:id/tracks", get(library::playlist_tracks))
        .route("/library/artwork/random", get(library::serve_random_artwork))
        .route("/library/artwork/:album_id", get(library::serve_artwork))
        .route("/library/genres", get(library::list_genres))
        .route("/library/genres/tracks", get(library::genre_tracks))
        .route("/tagger/lookup/:track_id", get(tagger_api::search_track_candidates))
        .route("/tagger/apply/:track_id", post(tagger_api::apply_tag_to_track))
        .route("/tagger/album/:album_id", post(tagger_api::apply_tag_to_album))
        .route("/tagger/auto-tag-all", post(tagger_api::auto_tag_all))
        .route("/player/state", get(player_api::get_state))
        .route("/player/play", post(player_api::play))
        .route("/player/pause", post(player_api::pause))
        .route("/player/resume", post(player_api::resume))
        .route("/player/stop", post(player_api::stop))
        .route("/player/volume", post(player_api::set_volume))
        .route("/player/next", post(player_api::next))
        .route("/player/previous", post(player_api::previous))
        .route("/queue", get(queue_api::list_queue))
        .route("/queue", post(queue_api::add_to_queue))
        .route("/queue/reorder", put(queue_api::reorder_queue))
        .route("/queue/move-before", post(queue_api::move_before))
        .route("/queue/move-after", post(queue_api::move_after))
        .route("/queue/clear", post(queue_api::clear_queue))
        .route("/queue/:id", delete(queue_api::remove_from_queue))
        .route("/sources", get(scan_api::list_sources))
        .route("/sources", post(scan_api::add_source))
        .route("/sources/:id", delete(scan_api::remove_source))
        .route("/scan", post(scan_api::trigger_scan))
        .route("/import/itunes", post(scan_api::import_itunes))
        .route("/settings", get(settings_api::get_settings))
        .route("/settings", post(settings_api::set_setting))
        .route("/audio/devices", get(audio_api::list_devices_with_current))
        .route("/audio/device", post(audio_api::set_device))
        .route("/radio/mode", get(radio_api::get_radio_mode))
        .route("/radio/mode", post(radio_api::set_radio_mode))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/check", get(auth::check))
        .route("/waveform/:track_id", get(waveform_api::get_waveform))
}
