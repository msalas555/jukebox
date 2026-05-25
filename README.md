# Jukebox

A lightweight, touchscreen-friendly jukebox — Rust backend + plain browser frontend.

## Features
- Scans local music folders (MP3, FLAC, OGG, M4A, WAV, AIFF, Opus)
- iTunes/Apple Music Library.xml import (playlists, ratings, play counts)
- Album art extraction and display
- Queue management with auto-advance
- Real-time WebSocket updates to browser
- Touch-optimized dark/light UI
- Works on Windows and Linux

## Quick Start

### Prerequisites
- Rust (https://rustup.rs)
- On Linux: `sudo apt install libasound2-dev pkg-config` (ALSA for audio)
- On Windows: no extra dependencies

### Build & Run
```bash
# Development build with debug logging
RUST_LOG=jukebox=debug cargo run

# Release build (optimized)
cargo build --release
./target/release/jukebox
```

Then open http://localhost:7863 in your browser (or set as kiosk URL).

### First Use
1. Go to **Settings** → click **Login as Admin**
2. Default credentials: username `admin`, password `admin`
3. Add your music folder path (e.g. `/home/user/Music` or `C:\Users\You\Music`)
4. Click **Scan Library**
5. Browse Albums or Artists, tap tracks to play or queue them

### iTunes Import
In Settings → iTunes Import, enter the full path to your `iTunes Library.xml` file.
This imports playlists, ratings, and play count metadata.

### Environment Variables
- `PORT` — HTTP port (default: 7863)
- `RUST_LOG` — Log level (default: `jukebox=debug`)

Example:
```bash
PORT=3000 RUST_LOG=jukebox=info ./target/release/jukebox
```

### Network Access
Jukebox binds to `0.0.0.0` by default, making it accessible from other devices on your network.
Access via `http://<your-ip>:7863` from another computer or phone.

**Note:** Audio plays on the server machine, not in the browser. This is a "jukebox" style player,
designed to control audio output from the server itself.

### Admin Authentication
Certain operations require admin login (default: `admin` / `admin`):

- Managing library sources (add/remove folders, scan)
- iTunes/Apple Music XML import
- Changing the audio output device
- Playing a track directly (skipping the queue) via the Play, Next, or Previous buttons
- Auto-tagging tracks and albums from MusicBrainz
- Clearing the queue

Queue reordering via drag-and-drop is restricted to admins in the UI (but the underlying API endpoints are open).

Admin sessions are token-based. The login token is stored in the browser's `localStorage` and automatically sent with protected API calls via `Authorization: Bearer <token>`. Logging out invalidates the server-side session.

All other functionality — browsing, searching, pausing/resuming, stopping, adding to queue, removing from queue, and volume control — is available without login.

### Kiosk Mode (Linux)
```bash
# Launch Chromium in kiosk mode pointing at the local server
chromium-browser --kiosk --app=http://localhost:7863
```

### Kiosk Mode (Windows)
```
"C:\Program Files\Google\Chrome\Application\chrome.exe" --kiosk --app=http://localhost:7863
```

## Architecture

```
jukebox/
  src/
    main.rs          # Axum server, startup
    api/             # HTTP routes + WebSocket handler
    auth.rs          # AdminAuth request extractor
    db/              # SQLx + SQLite models and queries
    scanner/         # Walk dirs, read tags (lofty), upsert tracks
    importers/       # iTunes XML parser
    player/          # rodio/CPAL audio playback state machine
    queue/           # Queue management + auto-advance loop
    events/          # broadcast channel for live UI updates
  migrations/        # SQLite schema
  web/               # Frontend (HTML + CSS + JS)
```

### WebSocket Events
The frontend receives real-time updates via WebSocket:
- `PlayerState` — Current track, position, volume, play status
- `QueueUpdated` — Queue contents changed
- `ScanProgress` — Library scan in progress
- `ScanComplete` — Library scan finished
- `LibraryUpdated` — Artists/albums/playlists changed

### REST API
Key endpoints:
- `POST /api/auth/login` — Authenticate (`{"username": "...", "password": "..."}`) → `{"token": "...", "username": "..."}`
- `POST /api/auth/logout` — Invalidate session (`{"token": "..."}`)
- `GET /api/auth/check?token=...` — Check if session is valid → `{"admin": true/false}`
- `GET /api/library/albums` — List all albums
- `GET /api/library/artists` — List all artists
- `GET /api/library/albums/:id/tracks` — Album track listing
- `GET /api/library/tracks/full` — All tracks with metadata
- `POST /api/player/play` — Play a track immediately (bypasses queue) *(admin only)*
- `POST /api/player/next` — Skip to next queued track (stops current) *(admin only)*
- `POST /api/player/previous` — Play previous track (bypasses queue) *(admin only)*
- `POST /api/player/pause` — Pause playback
- `POST /api/player/resume` — Resume playback
- `POST /api/player/stop` — Stop playback
- `POST /api/player/volume` — Set volume (`{"volume": 0-100}`)
- `POST /api/queue` — Add to queue (`{"track_id": "..."}`)
- `DELETE /api/queue/:id` — Remove from queue
- `POST /api/queue/clear` — Clear entire queue *(admin only)*
- `PUT /api/queue/reorder` — Reorder queue (UI restricted to admins)
- `POST /api/queue/move-before` / `move-after` — Drag-and-drop reordering (UI restricted to admins)
- `POST /api/sources` — Add music folder (`{"path": "..."}`) *(admin only)*
- `POST /api/scan` — Trigger library scan *(admin only)*
- `POST /api/tagger/apply/:track_id` — Auto-tag a track from MusicBrainz *(admin only)*
- `POST /api/tagger/album/:album_id` — Auto-tag an album from MusicBrainz *(admin only)*
- `POST /api/tagger/auto-tag-all` — Auto-tag all untagged tracks *(admin only)*
- `POST /api/audio/device` — Set audio output device *(admin only)*

## Data Location
- **Linux:** `~/.local/share/jukebox/`
- **Windows:** `%APPDATA%\Local\jukebox\`

## Supported Audio Formats
MP3, FLAC, OGG/Vorbis, WAV, AIFF, Opus (based on `rodio` features)

## Troubleshooting

### Linux: ALSA errors
```
Install ALSA development libraries:
sudo apt install libasound2-dev pkg-config
```

### No audio output
- Check system volume is not muted
- Ensure no other application is blocking the audio device
- On Linux, check `aplay -l` shows available audio devices

### Can't access from another device
- Check firewall allows port 7863
- Verify you're using the correct IP address (`ip addr` on Linux, `ipconfig` on Windows)
- Ensure the device is on the same network

### Database errors
The database is stored in the data directory shown above. If corrupted, delete `library.db` and re-scan.

### Missing album art
Album art is extracted from embedded metadata in audio files. If missing, files likely lack embedded artwork.