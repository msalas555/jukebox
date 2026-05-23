-- Add genre column to tracks
ALTER TABLE tracks ADD COLUMN genre TEXT;

-- Create index for genre queries
CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre);

-- Add play_count index for radio mode
CREATE INDEX IF NOT EXISTS idx_tracks_play_count ON tracks(play_count);

-- Add radio mode setting
INSERT OR IGNORE INTO settings(key, value) VALUES ('radio_mode', 'false');

-- Add audio output device setting
INSERT OR IGNORE INTO settings(key, value) VALUES ('audio_output_device', '');

-- Add playlist metadata for radio-generated playlists
ALTER TABLE playlists ADD COLUMN is_radio_temp INTEGER DEFAULT 0;

ALTER TABLE playlists ADD COLUMN seed_track_id TEXT;