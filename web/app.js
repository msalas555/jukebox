const API = `${window.location.origin}/api`;
const WS_URL = `ws://${window.location.host}/ws`;

const App = (() => {
  let ws = null;
  let playerState = { status: 'stopped', track_id: null, position_secs: 0, duration_secs: 0, volume: 80 };
  let currentAlbumTracks = [];
  let currentAlbumId = null;
  let searchTimer = null;
  let progressInterval = null;
  let songsState = { tracks: [], sortBy: 'title', sortDir: 'asc', page: 0, perPage: 100 };
  let adminToken = null;
  let isAdmin = false;
  let sidebarCollapsed = localStorage.getItem('sidebarCollapsed') === 'true';
  let currentWaveform = null;

  // --- Init ---
  function init() {
    initTheme();
    initSidebarState();
    setupNav();
    connectWS();
    loadArtists();
    loadAlbums();
    loadPlaylists();
    loadGenres();
    loadQueue();
    loadSources();
    loadAudioDevices();
    loadRadioMode();
    loadAdminSession();
    loadAutoTagSetting();
    startProgressTick();
    window.addEventListener('resize', () => {
      if (window.innerWidth > 768) closeSidebar();
    });
  }

  function setupNav() {
    document.querySelectorAll('.nav-btn[data-view]').forEach(btn => {
      btn.addEventListener('click', () => navigate(btn.dataset.view));
    });
    initSongsHandlers();
  }

  let sidebarOpen = false;
  function toggleSidebar() {
    sidebarOpen = !sidebarOpen;
    document.querySelector('.sidebar').classList.toggle('open', sidebarOpen);
    document.getElementById('sidebarOverlay').classList.toggle('open', sidebarOpen);
  }
  function closeSidebar() {
    if (!sidebarOpen) return;
    sidebarOpen = false;
    document.querySelector('.sidebar').classList.remove('open');
    document.getElementById('sidebarOverlay').classList.remove('open');
  }
  
  function initSidebarState() {
    if (sidebarCollapsed && window.innerWidth > 768) {
      document.querySelector('.sidebar').classList.add('collapsed');
    }
  }
  
  function toggleSidebarCollapse() {
    sidebarCollapsed = !sidebarCollapsed;
    const sidebar = document.querySelector('.sidebar');
    sidebar.classList.toggle('collapsed', sidebarCollapsed);
    localStorage.setItem('sidebarCollapsed', sidebarCollapsed);
    updateMiniPlayerPosition();
  }
  
  function updateMiniPlayerPosition() {
    const mini = document.getElementById('miniPlayer');
    if (mini && window.innerWidth > 768) {
      mini.style.left = sidebarCollapsed ? '60px' : 'var(--sidebar-w)';
    }
  }

  function navigate(view) {
    closeSidebar();
    document.querySelectorAll('.view').forEach(v => v.classList.remove('active'));
    document.querySelectorAll('.nav-btn').forEach(b => b.classList.remove('active'));
    const el = document.getElementById('view-' + view);
    if (el) el.classList.add('active');
    const btn = document.querySelector(`.nav-btn[data-view="${view}"]`);
    if (btn) btn.classList.add('active');
    if (view === 'queue') loadQueue();
    if (view === 'genres') loadGenres();
    if (view === 'settings') loadSources();
    if (view === 'songs') loadSongs();
    updatePlayerUI();
  }

  // --- WebSocket ---
  function connectWS() {
    ws = new WebSocket(WS_URL);
    ws.onmessage = e => {
      try { handleEvent(JSON.parse(e.data)); } catch {}
    };
    ws.onclose = () => setTimeout(connectWS, 2000);
  }

  function handleEvent(evt) {
    if (evt.type === 'PlayerState') {
      const prevTrackId = playerState.track_id;
      playerState = evt.data;
      updatePlayerUI();
      if (evt.data.track_id && evt.data.track_id !== prevTrackId) {
        loadWaveform(evt.data.track_id);
      }
    } else if (evt.type === 'QueueUpdated') {
      loadQueue();
    } else if (evt.type === 'ScanProgress') {
      toast(`Scanning: ${evt.data.scanned} found, ${evt.data.added} added`);
    } else if (evt.type === 'ScanComplete') {
      toast(`Scan done: ${evt.data.total} scanned, ${evt.data.added} new`, 'success');
      loadAlbums();
      loadArtists();
    } else if (evt.type === 'LibraryUpdated') {
      loadAlbums();
      loadArtists();
      loadPlaylists();
    } else if (evt.type === 'RadioModeChanged') {
      radioMode = evt.data;
      updateRadioModeUI();
    }
  }

  // --- Player UI ---
  function updatePlayerUI() {
    const { status, track_id, track_title, track_artist, album_id, position_secs, duration_secs, volume } = playerState;
    const isPlaying = status === 'playing';
    const isPaused = status === 'paused';

    document.getElementById('iconPlay').style.display = (isPlaying) ? 'none' : '';
    document.getElementById('iconPause').style.display = (isPlaying) ? '' : 'none';
    document.getElementById('spinRing').classList.toggle('spinning', isPlaying);

    const pct = duration_secs > 0 ? (position_secs / duration_secs) * 100 : 0;
    document.getElementById('progressBar').style.width = pct + '%';
    document.getElementById('npPos').textContent = fmtTime(position_secs);
    document.getElementById('npDur').textContent = fmtTime(duration_secs);

    document.getElementById('volumeSlider').value = volume;
    document.getElementById('volLabel').textContent = volume + '%';

    // Update now playing display
    document.getElementById('npTitle').textContent = track_title || 'Nothing Playing';
    document.getElementById('npArtist').textContent = track_artist || (status === 'stopped' ? 'Select a track to begin' : '');
    document.getElementById('npArt').src = album_id ? API + '/library/artwork/' + album_id : API + '/library/artwork/random';

    // Highlight playing track
    document.querySelectorAll('.track-row').forEach(r => {
      r.classList.toggle('playing', r.dataset.trackId === track_id);
    });

    // Mini-player bar
    updateMiniPlayer(status, isPlaying, track_title, track_artist, album_id, position_secs, duration_secs, pct);
    
    // Update waveform progress
    updateWaveformProgress(position_secs, duration_secs);
  }

  function updateMiniPlayer(status, isPlaying, track_title, track_artist, album_id, position_secs, duration_secs, pct) {
    const mini = document.getElementById('miniPlayer');
    if (!mini) return;
    const onHome = document.getElementById('view-home').classList.contains('active');
    const shouldShow = (status === 'playing' || status === 'paused') && !onHome;

    if (shouldShow) {
      mini.style.display = 'flex';
      requestAnimationFrame(() => mini.classList.remove('hidden'));
      document.getElementById('miniTitle').textContent = track_title || 'Unknown';
      document.getElementById('miniArtist').textContent = track_artist || '';
      document.getElementById('miniArt').src = album_id
        ? API + '/library/artwork/' + album_id
        : API + '/library/artwork/random';
      document.getElementById('miniProgressFill').style.width = pct + '%';
      document.getElementById('miniTime').textContent = fmtTime(position_secs) + ' / ' + fmtTime(duration_secs);
      document.getElementById('miniIconPlay').style.display = isPlaying ? 'none' : '';
      document.getElementById('miniIconPause').style.display = isPlaying ? '' : 'none';
      document.querySelector('.main-content').classList.add('has-mini-player');
    } else {
      mini.classList.add('hidden');
      setTimeout(() => {
        if (mini.classList.contains('hidden')) {
          mini.style.display = 'none';
        }
      }, 250);
      document.querySelector('.main-content').classList.remove('has-mini-player');
    }
  }

  function startProgressTick() {
    setInterval(() => {
      if (playerState.status === 'playing') {
        playerState.position_secs += 1;
        updatePlayerUI();
      }
    }, 1000);
  }

  // --- Library loaders ---
  async function loadArtists() {
    const artists = await apiFetch('/library/artists');
    if (!artists) return;
    const grid = document.getElementById('artistGrid');
    grid.innerHTML = artists.length === 0
      ? '<div class="empty-state"><p>No artists found</p><p class="muted">Add a folder in Settings</p></div>'
      : artists.map(a => `
        <div class="list-item" onclick="App.showAlbumsByArtist('${a.id}')">
          <div class="list-item-main">
            <div class="list-item-title">${esc(a.name)}</div>
          </div>
        </div>`).join('');
  }

  async function loadAlbums() {
    const albums = await apiFetch('/library/albums');
    if (!albums) return;
    const grid = document.getElementById('albumGrid');
    grid.innerHTML = albums.length === 0
      ? '<div class="empty-state"><p>No albums found</p><p class="muted">Add a folder in Settings and scan</p></div>'
      : albums.map(a => `
        <div class="art-card" onclick="App.showAlbum('${a.id}', '${esc(a.title).replace(/'/g, `\\'`)}', '')">
          <img class="art-card-img" src="${API}/library/artwork/${a.id}" alt="${esc(a.title)}" loading="lazy">
          <div class="art-card-body">
            <div class="art-card-title">${esc(a.title)}</div>
            <div class="art-card-sub">${a.year ? a.year : ''}</div>
          </div>
        </div>`).join('');
  }

  async function showAlbum(id, title, artist) {
    currentAlbumId = id;
    document.getElementById('detailAlbumTitle').textContent = title;
    document.getElementById('detailAlbumArtist').textContent = artist;
    document.getElementById('detailArt').src = `${API}/library/artwork/${id}`;
    navigate('album-detail');

    const tracks = await apiFetch(`/library/albums/${id}/tracks`);
    if (!tracks) return;
    currentAlbumTracks = tracks;
    renderTrackList('trackList', tracks);
  }

  function renderTrackList(containerId, tracks) {
    const el = document.getElementById(containerId);
    el.innerHTML = tracks.length === 0
      ? '<div class="empty-state"><p>No tracks</p></div>'
      : tracks.map((t, i) => `
        <div class="track-row" data-track-id="${t.id}">
          <span class="track-num">${t.track_number || (i+1)}</span>
          <div class="track-info">
            <div class="track-title">${esc(t.title)}</div>
            <div class="track-meta">${esc(t.artist_name || t.album_title || t.codec || '')}</div>
          </div>
          <span class="track-dur">${fmtTime(t.duration_secs)}</span>
          <div class="track-actions">
            <button class="icon-btn admin-only" title="Play now" onclick="App.playTrack('${t.id}')">
              <svg viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg>
            </button>
            <button class="icon-btn" title="Add to queue" onclick="App.addToQueue('${t.id}')">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
            </button>
            <button class="icon-btn admin-only" title="Auto-tag from MusicBrainz" onclick="App.autoTagTrack('${t.id}')">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/></svg>
            </button>
          </div>
        </div>`).join('');
    updateAdminUI();
  }

  async function loadPlaylists() {
    const playlists = await apiFetch('/library/playlists');
    if (!playlists) return;
    const grid = document.getElementById('playlistGrid');
    grid.innerHTML = playlists.length === 0
      ? '<div class="empty-state"><p>No playlists</p><p class="muted">Import from iTunes in Settings</p></div>'
      : playlists.map(p => `
        <div class="list-item" onclick="App.showPlaylist('${p.id}', '${esc(p.name).replace(/'/g, `\\'`)}')">
          <div class="list-item-main">
            <div class="list-item-title">${esc(p.name)}</div>
            <div class="list-item-sub">${p.source}</div>
          </div>
        </div>`).join('');
  }

  async function showPlaylist(id, name) {
    navigate('album-detail');
    document.getElementById('detailAlbumTitle').textContent = name;
    document.getElementById('detailAlbumArtist').textContent = 'Playlist';
    document.getElementById('detailArt').src = '';
    document.getElementById('back-btn') && (document.querySelector('.back-btn').onclick = () => navigate('playlists'));

    const tracks = await apiFetch(`/library/playlists/${id}/tracks`);
    if (!tracks) return;
    currentAlbumTracks = tracks;
    renderTrackList('trackList', tracks);
  }

  async function loadGenres() {
    const genres = await apiFetch('/library/genres');
    if (!genres) return;
    const grid = document.getElementById('genreGrid');
    grid.innerHTML = genres.length === 0
      ? '<div class="empty-state"><p>No genres found</p></div>'
      : genres.map(g => `
        <div class="list-item" onclick="App.showGenre('${esc(g).replace(/'/g, `\\'`)}')">
          <div class="list-item-main">
            <div class="list-item-title">${esc(g)}</div>
          </div>
        </div>`).join('');
  }

  async function showGenre(genre) {
    document.getElementById('genreDetailTitle').textContent = genre;
    navigate('genre-detail');
    const tracks = await apiFetch(`/library/genres/tracks?genre=${encodeURIComponent(genre)}`);
    if (!tracks) return;
    renderTrackList('genreTrackList', tracks);
  }

  async function loadSongs() {
    const tracks = await apiFetch('/library/tracks/full');
    if (!tracks) return;
    songsState.tracks = tracks;
    songsState.page = 0;
    renderSongs();
  }

  function renderSongs() {
    const sorted = [...songsState.tracks].sort((a, b) => {
      let valA, valB;
      if (songsState.sortBy === 'title') {
        valA = (a.title || a.file_path.split('/').pop() || '').toLowerCase();
        valB = (b.title || b.file_path.split('/').pop() || '').toLowerCase();
      } else if (songsState.sortBy === 'artist') {
        valA = (a.artist_name || 'unknown').toLowerCase();
        valB = (b.artist_name || 'unknown').toLowerCase();
      } else if (songsState.sortBy === 'album') {
        valA = (a.album_title || 'unknown').toLowerCase();
        valB = (b.album_title || 'unknown').toLowerCase();
      } else if (songsState.sortBy === 'duration') {
        valA = a.duration_secs || 0;
        valB = b.duration_secs || 0;
      } else {
        valA = 0; valB = 0;
      }
      
      if (typeof valA === 'number') {
        return songsState.sortDir === 'asc' ? valA - valB : valB - valA;
      }
      const cmp = valA.localeCompare(valB);
      return songsState.sortDir === 'asc' ? cmp : -cmp;
    });
    
    const start = songsState.page * songsState.perPage;
    const end = start + songsState.perPage;
    const pageTracks = sorted.slice(start, end);
    const totalPages = Math.ceil(sorted.length / songsState.perPage) || 1;
    
    const el = document.getElementById('songsList');
    el.innerHTML = pageTracks.length === 0
      ? '<div class="empty-state"><p>No songs found</p><p class="muted">Add music folders in Settings</p></div>'
      : pageTracks.map(t => {
          const title = t.title || t.file_path.split('/').pop() || 'Unknown';
          const fname = t.file_path.split('/').pop() || t.file_path;
          return `
            <div class="track-row" data-track-id="${t.id}" title="${esc(t.file_path)}">
              <span class="col-title">${esc(title)}</span>
              <span class="col-artist">${esc(t.artist_name || 'Unknown')}</span>
              <span class="col-album">${esc(t.album_title || 'Unknown')}</span>
              <span class="col-duration">${fmtTime(t.duration_secs)}</span>
              <span class="col-file">${esc(fname)}</span>
              <div class="track-actions">
                <button class="icon-btn admin-only" title="Play" onclick="App.playTrack('${t.id}')">
                  <svg viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21"/></svg>
                </button>
                <button class="icon-btn" title="Queue" onclick="App.addToQueue('${t.id}')">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
                </button>
                <button class="icon-btn admin-only" title="Auto-tag from MusicBrainz" onclick="App.autoTagTrack('${t.id}')">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/></svg>
                </button>
              </div>
            </div>`;
        }).join('');
    
    document.getElementById('songsPageInfo').textContent = `Page ${songsState.page + 1} / ${totalPages}`;
    document.getElementById('songsPrev').disabled = songsState.page === 0;
    document.getElementById('songsNext').disabled = songsState.page >= totalPages - 1;
    updateSortArrows();
    updateAdminUI();
  }

  function updateSortArrows() {
    document.querySelectorAll('.sort-header[data-col]').forEach(btn => {
      const arrow = btn.querySelector('.sort-arrow');
      if (btn.dataset.col === songsState.sortBy) {
        arrow.textContent = songsState.sortDir === 'asc' ? '↑' : '↓';
      } else {
        arrow.textContent = '↕';
      }
    });
  }

  function initSongsHandlers() {
    document.querySelectorAll('.sort-header[data-col]').forEach(btn => {
      btn.addEventListener('click', () => {
        const col = btn.dataset.col;
        if (songsState.sortBy === col) {
          songsState.sortDir = songsState.sortDir === 'asc' ? 'desc' : 'asc';
        } else {
          songsState.sortBy = col;
          songsState.sortDir = 'asc';
        }
        songsState.page = 0;
        renderSongs();
      });
    });
    
    document.getElementById('songsPrev').addEventListener('click', () => {
      if (songsState.page > 0) { songsState.page--; renderSongs(); }
    });
    document.getElementById('songsNext').addEventListener('click', () => {
      const totalPages = Math.ceil(songsState.tracks.length / songsState.perPage) || 1;
      if (songsState.page < totalPages - 1) { songsState.page++; renderSongs(); }
    });
  }

  async function showAlbumsByArtist(artistId) {
    const albums = await apiFetch(`/library/albums?artist_id=${encodeURIComponent(artistId)}`);
    if (!albums) return;
    const grid = document.getElementById('albumGrid');
    grid.innerHTML = albums.length === 0
      ? '<div class="empty-state"><p>No albums for this artist</p></div>'
      : albums.map(a => `
        <div class="art-card" onclick="App.showAlbum('${a.id}', '${esc(a.title).replace(/'/g, `\\'`)}', '')">
          <img class="art-card-img" src="${API}/library/artwork/${a.id}" alt="${esc(a.title)}" loading="lazy">
          <div class="art-card-body">
            <div class="art-card-title">${esc(a.title)}</div>
            <div class="art-card-sub">${a.year ? a.year : ''}</div>
          </div>
        </div>`).join('');
    navigate('albums');
  }

  // --- Search ---
  function debounceSearch(q) {
    clearTimeout(searchTimer);
    if (!q.trim()) { document.getElementById('searchResults').innerHTML = ''; return; }
    searchTimer = setTimeout(() => doSearch(q), 300);
  }

  async function doSearch(q) {
    const results = await apiFetch(`/library/search?q=${encodeURIComponent(q)}`);
    if (!results) return;
    renderTrackList('searchResults', results);
  }

  // --- Queue ---
  async function loadQueue() {
    const entries = await apiFetch('/queue');
    if (!entries) return;
    const list = document.getElementById('queueList');
    const empty = document.getElementById('queueEmpty');
    if (entries.length === 0) {
      list.innerHTML = '';
      empty.style.display = 'flex';
      return;
    }
    empty.style.display = 'none';
    list.innerHTML = entries.map((e, i) => `
      <div class="queue-item" 
           data-entry-id="${e.id}"
           draggable="true">
        <div class="queue-drag-handle" title="Drag to reorder">
          <svg viewBox="0 0 24 24" fill="currentColor" width="16" height="16">
            <circle cx="9" cy="6" r="1.5"/>
            <circle cx="15" cy="6" r="1.5"/>
            <circle cx="9" cy="12" r="1.5"/>
            <circle cx="15" cy="12" r="1.5"/>
            <circle cx="9" cy="18" r="1.5"/>
            <circle cx="15" cy="18" r="1.5"/>
          </svg>
        </div>
        <span class="queue-num">${i+1}</span>
        <div class="queue-track-info">
          <div class="queue-title">${esc(e.track_title || e.track_id)}</div>
          <div class="queue-artist">${esc(e.track_artist || '')}</div>
        </div>
        <button class="icon-btn" title="Remove" onclick="App.removeFromQueue('${e.id}')">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <line x1="18" y1="6" x2="6" y2="18"/>
            <line x1="6" y1="6" x2="18" y2="18"/>
          </svg>
        </button>
      </div>`).join('');
    
    // Add drag handlers
    list.querySelectorAll('.queue-item').forEach(item => {
      item.addEventListener('dragstart', queueDragStart);
      item.addEventListener('dragover', queueDragOver);
      item.addEventListener('drop', queueDrop);
      item.addEventListener('dragend', queueDragEnd);
    });
    updateQueueDragState();
  }

  let draggedQueueItem = null;

  function queueDragStart(e) {
    draggedQueueItem = e.target.closest('.queue-item');
    draggedQueueItem.classList.add('dragging');
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', draggedQueueItem.dataset.entryId);
  }

  function queueDragOver(e) {
    e.preventDefault();
    document.querySelectorAll('.drop-indicator').forEach(el => el.remove());
    const item = e.target.closest('.queue-item');
    if (!item || item === draggedQueueItem) return;
    
    const rect = item.getBoundingClientRect();
    const dropPos = e.clientY < rect.top + rect.height / 2 ? 'before' : 'after';
    
    const indicator = document.createElement('div');
    indicator.className = 'drop-indicator';
    item.insertAdjacentElement(dropPos === 'before' ? 'beforebegin' : 'afterend', indicator);
  }

  async function queueDrop(e) {
    e.preventDefault();
    const dropTarget = e.target.closest('.queue-item');
    if (!dropTarget || !draggedQueueItem) {
      toast('Invalid drop target', 'error');
      cleanupDrag();
      return;
    }
    
    const draggedId = draggedQueueItem.dataset.entryId;
    const targetId = dropTarget.dataset.entryId;
    
    if (draggedId === targetId) {
      cleanupDrag();
      return;
    }
    
    const rect = dropTarget.getBoundingClientRect();
    const insertBefore = e.clientY < rect.top + rect.height / 2;
    
    cleanupDrag();
    
    const endpoint = insertBefore ? '/queue/move-before' : '/queue/move-after';
    const r = await apiPost(endpoint, { entry_id: draggedId, target_id: targetId });
    
    if (!r.ok) {
      toast('Failed to reorder queue', 'error');
    }
  }

  function cleanupDrag() {
    document.querySelectorAll('.drop-indicator').forEach(el => el.remove());
    if (draggedQueueItem) {
      draggedQueueItem.classList.remove('dragging');
      draggedQueueItem = null;
    }
  }

  function queueDragEnd(e) {
    cleanupDrag();
  }

  async function setOutputDevice(deviceName) {
    const r = await apiPost('/audio/device', { device: deviceName });
    if (r.ok) {
      toast('Audio output changed', 'success');
    } else {
      toast('Failed to change audio output. Admin login required.', 'error');
      adminToken = null; isAdmin = false; updateAdminUI();
    }
  }

  async function loadAudioDevices() {
    const devices = await apiFetch('/audio/devices');
    if (!devices) return;
    const select = document.getElementById('audioOutputSelect');
    if (!select) return;
    select.innerHTML = devices.map(d => 
      `<option value="${esc(d.name)}" ${d.is_current ? 'selected' : ''}>${esc(d.name)}${d.is_default ? ' (default)' : ''}</option>`
    ).join('');
  }

  async function loadAutoTagSetting() {
    const resp = await apiFetch('/settings');
    if (resp && resp.auto_tag_on_scan) {
      const cb = document.getElementById('autoTagOnScan');
      if (cb) cb.checked = resp.auto_tag_on_scan === 'true';
    }
  }

  // --- Radio Mode ---
  let radioMode = false;

  async function loadRadioMode() {
    const state = await apiFetch('/radio/mode');
    if (state) {
      radioMode = state.enabled;
      updateRadioModeUI();
    }
  }

  function updateRadioModeUI() {
    const btn = document.getElementById('radioModeToggle');
    if (!btn) return;
    btn.classList.toggle('active', radioMode);
    btn.title = radioMode ? 'Radio Mode: ON' : 'Radio Mode: OFF';
  }

  async function toggleRadioMode() {
    radioMode = !radioMode;
    await apiPost('/radio/mode', { enabled: radioMode });
    updateRadioModeUI();
    toast(radioMode ? 'Radio mode enabled' : 'Radio mode disabled', 'success');
  }

  // --- Auto-Tagging ---
  async function toggleAutoTagOnScan(enabled) {
    const r = await apiPost('/settings', { key: 'auto_tag_on_scan', value: enabled ? 'true' : 'false' });
    if (r.ok) {
      toast(enabled ? 'Auto-tag on scan enabled' : 'Auto-tag on scan disabled', 'success');
    }
  }

  async function autoTagTrack(trackId) {
    const candidates = await apiFetch(`/tagger/lookup/${trackId}`);
    if (!candidates || !candidates.candidates || candidates.candidates.length === 0) {
      toast('No matches found on MusicBrainz', 'warning');
      return;
    }
    const r = await apiPost(`/tagger/apply/${trackId}`, { candidate_index: 0 });
    if (r.ok) {
      const c = candidates.candidates[0];
      toast('Tagged: ' + (c.title || '') + ' by ' + (c.artist || 'unknown'), 'success');
      loadAlbums();
    } else {
      toast('Failed to tag track: ' + (r.error || 'unknown error'), 'error');
    }
  }

  async function autoTagAlbum(albumId) {
    const r = await apiPost(`/tagger/album/${albumId}`, {});
    if (r.ok) {
      toast('Album tagged and artwork updated', 'success');
      loadAlbums();
    } else {
      toast('Failed to tag album: ' + (r.error || 'unknown error'), 'error');
    }
  }

  async function autoTagCurrentAlbum() {
    if (currentAlbumId) {
      await autoTagAlbum(currentAlbumId);
    }
  }

  async function autoTagAll() {
    try {
      const headers = { 'Content-Type': 'application/json' };
      if (adminToken) headers['Authorization'] = 'Bearer ' + adminToken;
      const r = await fetch(API + '/tagger/auto-tag-all', {
        method: 'POST',
        headers,
        body: JSON.stringify({ force: false })
      });
      if (r.ok) {
        const data = await r.json();
        let msg = 'Tagged ' + data.tagged + ' of ' + data.total + ' items';
        if (data.failures && data.failures.length > 0) {
          const firstFew = data.failures.slice(0, 3).map(f => f.file_path.split('/').pop() + ': ' + f.reason).join('; ');
          msg += '\nFailures: ' + firstFew;
          if (data.failures.length > 3) msg += ' (+' + (data.failures.length - 3) + ' more)';
        }
        toast(msg, data.failures && data.failures.length > 0 ? 'warning' : 'success');
        loadAlbums();
      } else {
        const errBody = await r.text().catch(() => 'Unknown error');
        let error = errBody;
        try { error = JSON.parse(errBody).error || errBody; } catch {}
        toast('Auto-tag failed: ' + error, 'error');
      }
    } catch (e) {
      toast('Auto-tag failed. Admin login required.', 'error');
    }
  }

  // --- Sources/Settings ---
  async function loadSources() {
    let sources = await apiFetch('/sources/stats');
    if (!sources) sources = await apiFetch('/sources');
    if (!sources) return;
    
    document.getElementById('sourcesList').innerHTML = sources.length === 0
      ? '<p style="color:var(--color-text-faint);font-size:.875rem">No folders added yet</p>'
      : sources.map(s => {
          const scanned = s.last_scanned 
            ? new Date(s.last_scanned).toLocaleString()
            : 'Never';
          const trackCount = s.track_count !== undefined ? s.track_count : 0;
          return `
            <div class="source-row">
              <div class="source-info">
                <div class="source-path">${esc(s.path)}</div>
                <div class="source-meta">
                  <span>${trackCount} tracks</span>
                  <span>Last scanned: ${scanned}</span>
                </div>
              </div>
              <button class="icon-btn" title="Remove" onclick="App.removeSource('${s.id}')">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <line x1="18" y1="6" x2="6" y2="18"/>
                  <line x1="6" y1="6" x2="18" y2="18"/>
                </svg>
              </button>
            </div>`;
        }).join('');
  }

  async function addSource() {
    const input = document.getElementById('sourcePathInput');
    const path = input.value.trim();
    if (!path) {
      toast('Please enter a folder path', 'warning');
      return;
    }

    const existing = await apiFetch('/sources');
    if (existing && existing.some(s => s.path === path)) {
      toast('Folder already exists', 'warning');
      return;
    }

    const r = await apiPost('/sources', { path });
    if (r.ok) {
      input.value = '';
      loadSources();
      toast('Folder added successfully', 'success');
    } else {
      toast('Failed to add folder. Admin login required.', 'error');
      adminToken = null; isAdmin = false; updateAdminUI();
    }
  }

  async function removeSource(id) {
    const r = await apiDelete(`/sources/${id}`);
    if (r.ok) {
      loadSources();
    } else {
      toast('Admin login required', 'error');
      adminToken = null; isAdmin = false; updateAdminUI();
    }
  }

  async function triggerScan() {
    const r = await apiPost('/scan', {});
    if (r.ok) {
      toast('Scan started...');
    } else {
      toast('Admin login required', 'error');
      adminToken = null; isAdmin = false; updateAdminUI();
    }
  }

  async function importItunes() {
    const xml = document.getElementById('itunesXmlInput').value.trim();
    if (!xml) return;
    const r = await apiPost('/import/itunes', { xml_path: xml });
    if (r.ok) {
      toast('iTunes import started...');
    } else {
      toast('Admin login required', 'error');
      adminToken = null; isAdmin = false; updateAdminUI();
    }
  }

  function setTheme(theme) {
    document.documentElement.setAttribute('data-theme', theme);
    try {
      localStorage.setItem('jukebox-theme', theme);
    } catch (e) {}
  }

  function initTheme() {
    let theme = 'dark';
    try {
      theme = localStorage.getItem('jukebox-theme') || 'dark';
    } catch (e) {}
    document.documentElement.setAttribute('data-theme', theme);
    const select = document.getElementById('themeSelect');
    if (select) select.value = theme;
  }

  // --- Player controls ---
  async function playTrack(id) {
    requireAdmin(async () => {
      await apiPost('/player/play', { track_id: id });
    });
  }

  async function addToQueue(id) {
    await apiPost('/queue', { track_id: id });
    toast('Added to queue', 'success');
  }

  async function removeFromQueue(id) {
    await apiDelete(`/queue/${id}`);
  }

  async function clearQueue() {
    await apiPost('/queue/clear', {});
  }

  async function queueAll() {
    for (const t of currentAlbumTracks) {
      await apiPost('/queue', { track_id: t.id });
    }
    toast(`${currentAlbumTracks.length} tracks queued`, 'success');
  }

  async function togglePlayPause() {
    if (playerState.status === 'playing') {
      await apiPost('/player/pause', {});
    } else {
      await apiPost('/player/resume', {});
    }
  }

  async function next() {
    requireAdmin(async () => {
      await apiPost('/player/next', {});
    });
  }

  async function prev() {
    requireAdmin(async () => {
      await apiPost('/player/previous', {});
    });
  }

  async function setVolume(val) {
    await apiPost('/player/volume', { volume: parseInt(val) });
    document.getElementById('volLabel').textContent = val + '%';
  }

  // --- Utilities ---
  async function apiFetch(path) {
    try {
      const r = await fetch(API + path);
      if (!r.ok) throw new Error(r.statusText);
      return await r.json();
    } catch (e) {
      console.warn('API error', path, e);
      return null;
    }
  }

  async function apiPost(path, body) {
    try {
      const headers = { 'Content-Type': 'application/json' };
      if (adminToken) headers['Authorization'] = 'Bearer ' + adminToken;
      const r = await fetch(API + path, {
        method: 'POST',
        headers,
        body: JSON.stringify(body)
      });
      if (r.ok) {
        const text = await r.text();
        if (!text) return { ok: true };
        return { ok: true, data: JSON.parse(text) };
      }
      let error = await r.text().catch(() => 'Unknown error');
      try { error = JSON.parse(error).error || error; } catch {}
      return { ok: false, error };
    } catch (e) {
      return { ok: false, error: 'Network error' };
    }
  }

  async function apiPut(path, body) {
    try {
      const headers = { 'Content-Type': 'application/json' };
      if (adminToken) headers['Authorization'] = 'Bearer ' + adminToken;
      const r = await fetch(API + path, {
        method: 'PUT',
        headers,
        body: JSON.stringify(body)
      });
      if (r.ok) {
        const text = await r.text();
        if (!text) return { ok: true };
        return { ok: true, data: JSON.parse(text) };
      }
      let error = await r.text().catch(() => 'Unknown error');
      try { error = JSON.parse(error).error || error; } catch {}
      return { ok: false, error };
    } catch (e) {
      return { ok: false, error: 'Network error' };
    }
  }

  async function apiDelete(path) {
    try {
      const headers = {};
      if (adminToken) headers['Authorization'] = 'Bearer ' + adminToken;
      const r = await fetch(API + path, {
        method: 'DELETE',
        headers
      });
      if (r.ok) {
        const text = await r.text();
        if (!text) return { ok: true };
        return { ok: true, data: JSON.parse(text) };
      }
      let error = await r.text().catch(() => 'Unknown error');
      try { error = JSON.parse(error).error || error; } catch {}
      return { ok: false, error };
    } catch (e) {
      return { ok: false, error: 'Network error' };
    }
  }

  function fmtTime(secs) {
    if (!secs || isNaN(secs)) return '0:00';
    const s = Math.floor(secs);
    const m = Math.floor(s / 60);
    const ss = String(s % 60).padStart(2, '0');
    return `${m}:${ss}`;
  }

  function esc(str) {
    if (!str) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function toast(msg, type = '') {
    const container = document.getElementById('toastContainer');
    const el = document.createElement('div');
    el.className = 'toast' + (type ? ' ' + type : '');
    el.textContent = msg;
    container.appendChild(el);
    setTimeout(() => el.remove(), 3500);
  }

  // --- Admin Auth ---
  function loadAdminSession() {
    try {
      const saved = localStorage.getItem('jukebox-admin-token');
      if (saved) {
        adminToken = saved;
        checkAdminStatus();
      }
    } catch (e) {}
  }

  async function checkAdminStatus() {
    const resp = await apiFetch('/auth/check?token=' + encodeURIComponent(adminToken || ''));
    isAdmin = resp && resp.admin;
    updateAdminUI();
  }

  function updateAdminUI() {
    const adminBtn = document.getElementById('adminBtn');
    if (isAdmin) {
      if (adminBtn) { adminBtn.textContent = 'Logout'; adminBtn.onclick = function() { App.logoutAdmin(); }; }
    } else {
      if (adminBtn) { adminBtn.textContent = 'Login as Admin'; adminBtn.onclick = function() { App.requireAdmin(function(){}); }; }
    }
    updateQueueDragState();
    document.querySelectorAll('.admin-only').forEach(el => {
      el.style.display = isAdmin ? '' : 'none';
    });
  }

  function updateQueueDragState() {
    document.querySelectorAll('.queue-drag-handle').forEach(h => {
      h.style.display = isAdmin ? '' : 'none';
    });
    document.querySelectorAll('.queue-item').forEach(item => {
      item.draggable = isAdmin;
      if (!isAdmin) item.style.cursor = 'default';
      else item.style.cursor = 'grab';
    });
  }

  function requireAdmin(action) {
    if (isAdmin) { action(); return; }
    showLoginModal(action);
  }

  function showLoginModal(onSuccess) {
    const modal = document.getElementById('loginModal');
    const usernameInput = document.getElementById('loginUsername');
    const passwordInput = document.getElementById('loginPassword');
    const errorEl = document.getElementById('loginError');
    modal.style.display = 'flex';
    usernameInput.value = '';
    passwordInput.value = '';
    errorEl.style.display = 'none';
    usernameInput.focus();

    modal.dataset.onSuccess = 'pending';

    window._loginSuccessCallback = onSuccess;
  }

  function closeLogin() {
    document.getElementById('loginModal').style.display = 'none';
    window._loginSuccessCallback = null;
  }

  async function handleLogin(e) {
    e.preventDefault();
    const username = document.getElementById('loginUsername').value.trim();
    const password = document.getElementById('loginPassword').value;
    const errorEl = document.getElementById('loginError');

    if (!username || !password) {
      errorEl.textContent = 'Please fill in both fields';
      errorEl.style.display = 'block';
      return;
    }

    try {
      const r = await fetch(API + '/auth/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ username, password })
      });

      if (!r.ok) {
        errorEl.textContent = 'Invalid credentials';
        errorEl.style.display = 'block';
        return;
      }

      const data = await r.json();
      adminToken = data.token;
      isAdmin = true;

      try {
        localStorage.setItem('jukebox-admin-token', adminToken);
      } catch (e) {}

      const cb = window._loginSuccessCallback;
      updateAdminUI();
      closeLogin();
      toast('Logged in as admin', 'success');

      if (cb) {
        cb();
      }
    } catch (e) {
      errorEl.textContent = 'Login failed';
      errorEl.style.display = 'block';
    }
  }

  async function logoutAdmin() {
    if (adminToken) {
      await apiPost('/auth/logout', { token: adminToken });
    }
    adminToken = null;
    isAdmin = false;
    try { localStorage.removeItem('jukebox-admin-token'); } catch (e) {}
    updateAdminUI();
    toast('Logged out', 'success');
  }

  // --- Waveform Visualization ---
  async function loadWaveform(trackId) {
    const canvas = document.getElementById('waveformCanvas');
    if (!canvas) return;
    
    const ctx = canvas.getContext('2d');
    canvas.classList.add('loading');
    
    try {
      const r = await fetch(API + '/waveform/' + trackId);
      if (!r.ok) {
        canvas.classList.remove('loading');
        clearWaveform();
        return;
      }
      
      const data = await r.json();
      currentWaveform = data.peaks;
      canvas.classList.remove('loading');
      renderWaveform(data.peaks, data.duration, 0);
    } catch (e) {
      canvas.classList.remove('loading');
      clearWaveform();
    }
  }
  
  function renderWaveform(peaks, duration, currentTime) {
    const canvas = document.getElementById('waveformCanvas');
    if (!canvas || !peaks || peaks.length === 0) return;
    
    const ctx = canvas.getContext('2d');
    const dpr = window.devicePixelRatio || 1;
    
    canvas.width = canvas.offsetWidth * dpr;
    canvas.height = canvas.offsetHeight * dpr;
    ctx.scale(dpr, dpr);
    
    const width = canvas.offsetWidth;
    const height = canvas.offsetHeight;
    const barWidth = width / peaks.length;
    const progress = duration > 0 ? currentTime / duration : 0;
    const progressX = width * progress;
    
    ctx.clearRect(0, 0, width, height);
    
    const mutedColor = getComputedStyle(document.documentElement).getPropertyValue('--color-text-faint').trim() || '#555';
    const activeColor = getComputedStyle(document.documentElement).getPropertyValue('--color-primary').trim() || '#e05c1a';
    
    ctx.beginPath();
    ctx.moveTo(0, height / 2);
    
    for (let i = 0; i < peaks.length; i++) {
      const x = i * barWidth;
      const barHeight = peaks[i] * (height * 0.8);
      const y = (height - barHeight) / 2;
      
      const isPlayed = x < progressX;
      ctx.fillStyle = isPlayed ? activeColor : mutedColor;
      
      ctx.fillRect(x, y, barWidth - 1, barHeight);
    }
  }
  
  function updateWaveformProgress(position, duration) {
    if (currentWaveform) {
      renderWaveform(currentWaveform, duration, position);
    }
  }
  
  function clearWaveform() {
    const canvas = document.getElementById('waveformCanvas');
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    currentWaveform = null;
  }

  return {
    init, navigate,
    toggleSidebar, closeSidebar, toggleSidebarCollapse,
    showAlbum, showPlaylist, showGenre, showAlbumsByArtist,
    playTrack, addToQueue, removeFromQueue, clearQueue, queueAll,
    togglePlayPause, next, prev, setVolume,
    addSource, removeSource, triggerScan, importItunes,
    setTheme, setOutputDevice, toggleRadioMode, debounceSearch,
    handleLogin, closeLogin, logoutAdmin, requireAdmin,
    toggleAutoTagOnScan, autoTagTrack, autoTagAlbum, autoTagAll, autoTagCurrentAlbum,
  };
})();

document.addEventListener('DOMContentLoaded', App.init);
