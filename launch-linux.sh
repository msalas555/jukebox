#!/usr/bin/env bash
set -e
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# Build if needed
if [ ! -f target/release/jukebox ]; then
  echo "Building jukebox..."
  cargo build --release
fi

# Start server in background
./target/release/jukebox &
SERVER_PID=$!
echo "Server PID: $SERVER_PID"

# Wait for it to be ready
sleep 1

# Open in browser (or kiosk mode if --kiosk flag passed)
if [ "$1" = "--kiosk" ]; then
  chromium-browser --kiosk --app=http://localhost:7863 2>/dev/null || \
  firefox --kiosk http://localhost:7863 2>/dev/null || \
  xdg-open http://localhost:7863
else
  xdg-open http://localhost:7863 2>/dev/null || echo "Open http://localhost:7863"
fi

wait $SERVER_PID
