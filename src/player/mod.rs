use crate::events::{AppEvent, EventBus, PlayerStateEvent};
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use crossbeam_channel::{self as channel, Sender};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::{fs::File, io::BufReader, path::Path, time::Instant};
use tracing::error;

#[derive(Debug, Clone, PartialEq)]
pub enum PlayStatus {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AudioDevice {
    pub name: String,
    pub is_default: bool,
    pub is_current: bool,
}

enum PlayerCommand {
    Play {
        path: std::path::PathBuf,
        track_id: String,
        title: Option<String>,
        artist: Option<String>,
        album_id: Option<String>,
        duration: f64,
        reply: Sender<Result<()>>,
    },
    Pause {
        reply: Sender<()>,
    },
    Resume {
        reply: Sender<()>,
    },
    Stop {
        reply: Sender<()>,
    },
    SetVolume {
        vol: u8,
        reply: Sender<()>,
    },
    IsFinished {
        reply: Sender<bool>,
    },
    GetState {
        reply: Sender<PlayerStateEvent>,
    },
    Prev {
        reply: Sender<Option<String>>,
    },
    SwitchDevice {
        device_name: String,
        reply: Sender<bool>,
    },
}

struct PlayerInner {
    sink: Option<Sink>,
    _stream: Option<OutputStream>,
    stream_handle: Option<OutputStreamHandle>,
    status: PlayStatus,
    current_track_id: Option<String>,
    current_title: Option<String>,
    current_artist: Option<String>,
    current_album_id: Option<String>,
    current_duration: f64,
    play_start: Option<Instant>,
    paused_position: f64,
    volume: u8,
    history: Vec<String>,
    current_file_path: Option<std::path::PathBuf>,
}

pub struct Player {
    cmd_tx: Sender<PlayerCommand>,
}

impl Player {
    pub fn new(events: EventBus) -> Self {
        let (cmd_tx, cmd_rx) = channel::unbounded::<PlayerCommand>();

        std::thread::spawn(move || {
            let (stream, handle) = match OutputStream::try_default() {
                Ok(pair) => (Some(pair.0), Some(pair.1)),
                Err(e) => {
                    error!("Audio output unavailable: {e}");
                    (None, None)
                }
            };

            let mut inner = PlayerInner {
                sink: None,
                _stream: stream,
                stream_handle: handle,
                status: PlayStatus::Stopped,
                current_track_id: None,
                current_title: None,
                current_artist: None,
                current_album_id: None,
                current_duration: 0.0,
                play_start: None,
                paused_position: 0.0,
                volume: 80,
                history: Vec::new(),
                current_file_path: None,
            };

            while let Ok(cmd) = cmd_rx.recv() {
                match cmd {
                    PlayerCommand::Play {
                        path,
                        track_id,
                        title,
                        artist,
                        album_id,
                        duration,
                        reply,
                    } => {
                        if let Some(ref prev_id) = inner.current_track_id {
                            inner.history.push(prev_id.clone());
                            if inner.history.len() > 50 {
                                inner.history.remove(0);
                            }
                        }
                        let result = Self::play_file_inner(&mut inner, &path, &track_id, &title, &artist, &album_id, duration);
                        let _ = reply.send(result);
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                    PlayerCommand::Pause { reply } => {
                        Self::pause_inner(&mut inner);
                        let _ = reply.send(());
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                    PlayerCommand::Resume { reply } => {
                        Self::resume_inner(&mut inner);
                        let _ = reply.send(());
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                    PlayerCommand::Stop { reply } => {
                        Self::stop_inner(&mut inner);
                        let _ = reply.send(());
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                    PlayerCommand::SetVolume { vol, reply } => {
                        inner.volume = vol.min(100);
                        if let Some(s) = &inner.sink {
                            s.set_volume(inner.volume as f32 / 100.0);
                        }
                        let _ = reply.send(());
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                    PlayerCommand::IsFinished { reply } => {
                        let finished = match &inner.sink {
                            Some(s) => s.empty(),
                            None => true,
                        };
                        let _ = reply.send(finished);
                    }
                    PlayerCommand::GetState { reply } => {
                        let state = Self::state_inner(&inner);
                        let _ = reply.send(state);
                    }
                    PlayerCommand::Prev { reply } => {
                        let prev_id = inner.history.pop();
                        let _ = reply.send(prev_id);
                    }
                    PlayerCommand::SwitchDevice { device_name, reply } => {
                        let success = Self::switch_device_inner(&mut inner, &device_name);
                        let _ = reply.send(success);
                        let state = Self::state_inner(&inner);
                        events.publish(AppEvent::PlayerState(state));
                    }
                }
            }
        });

        Self { cmd_tx }
    }

    pub fn play_file(&self, path: &Path, track_id: &str, title: Option<&str>, artist: Option<&str>, album_id: Option<&str>, duration: f64) -> Result<()> {
        let (reply_tx, reply_rx) = channel::bounded(1);
        self.cmd_tx.send(PlayerCommand::Play {
            path: path.to_path_buf(),
            track_id: track_id.to_string(),
            title: title.map(String::from),
            artist: artist.map(String::from),
            album_id: album_id.map(String::from),
            duration,
            reply: reply_tx,
        })?;
        reply_rx.recv()?
    }

    pub fn pause(&self) {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::Pause { reply: reply_tx });
        let _ = reply_rx.recv();
    }

    pub fn resume(&self) {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::Resume { reply: reply_tx });
        let _ = reply_rx.recv();
    }

    pub fn stop(&self) {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::Stop { reply: reply_tx });
        let _ = reply_rx.recv();
    }

    pub fn set_volume(&self, vol: u8) {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::SetVolume { vol, reply: reply_tx });
        let _ = reply_rx.recv();
    }

    pub fn is_finished(&self) -> bool {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::IsFinished { reply: reply_tx });
        reply_rx.recv().unwrap_or(true)
    }

    pub fn get_state(&self) -> PlayerStateEvent {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::GetState { reply: reply_tx });
        reply_rx.recv().unwrap_or_else(|_| PlayerStateEvent {
            status: "stopped".into(),
            track_id: None,
            track_title: None,
            track_artist: None,
            album_id: None,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 80,
        })
    }

    pub fn prev(&self) -> Option<String> {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::Prev { reply: reply_tx });
        reply_rx.recv().unwrap_or(None)
    }

    pub fn switch_device(&self, device_name: &str) -> bool {
        let (reply_tx, reply_rx) = channel::bounded(1);
        let _ = self.cmd_tx.send(PlayerCommand::SwitchDevice {
            device_name: device_name.to_string(),
            reply: reply_tx,
        });
        reply_rx.recv().unwrap_or(false)
    }

    pub fn enumerate_output_devices() -> Vec<AudioDevice> {
        let host = cpal::default_host();
        let default_device_name = host.default_output_device()
            .and_then(|d| d.name().ok());
        
        host.output_devices()
            .ok()
            .map(|devices| {
                devices.filter_map(|d| {
                    d.name().ok().map(|name| AudioDevice {
                        name: name.clone(),
                        is_default: default_device_name.as_ref() == Some(&name),
                        is_current: false,
                    })
                }).collect()
            })
            .unwrap_or_default()
    }

    fn play_file_inner(
        inner: &mut PlayerInner,
        path: &Path,
        track_id: &str,
        title: &Option<String>,
        artist: &Option<String>,
        album_id: &Option<String>,
        duration: f64,
    ) -> Result<()> {
        if let Some(s) = inner.sink.take() {
            s.stop();
        }
        if let Some(handle) = &inner.stream_handle {
            let file = File::open(path)?;
            let source = Decoder::new(BufReader::new(file))?;
            let sink = Sink::try_new(handle)?;
            sink.set_volume(inner.volume as f32 / 100.0);
            sink.append(source);
            inner.sink = Some(sink);
            inner.status = PlayStatus::Playing;
            inner.current_track_id = Some(track_id.to_string());
            inner.current_title = title.clone();
            inner.current_artist = artist.clone();
            inner.current_album_id = album_id.clone();
            inner.current_duration = duration;
            inner.play_start = Some(Instant::now());
            inner.paused_position = 0.0;
            inner.current_file_path = Some(path.to_path_buf());
        }
        Ok(())
    }

    fn pause_inner(inner: &mut PlayerInner) {
        if inner.status == PlayStatus::Playing {
            if let Some(s) = &inner.sink {
                s.pause();
            }
            if let Some(start) = inner.play_start.take() {
                inner.paused_position += start.elapsed().as_secs_f64();
            }
            inner.status = PlayStatus::Paused;
        }
    }

    fn resume_inner(inner: &mut PlayerInner) {
        if inner.status == PlayStatus::Paused {
            if let Some(s) = &inner.sink {
                s.play();
            }
            inner.play_start = Some(Instant::now());
            inner.status = PlayStatus::Playing;
        }
    }

    fn stop_inner(inner: &mut PlayerInner) {
        if let Some(s) = inner.sink.take() {
            s.stop();
        }
        inner.status = PlayStatus::Stopped;
        inner.current_track_id = None;
        inner.current_title = None;
        inner.current_artist = None;
        inner.current_duration = 0.0;
        inner.play_start = None;
        inner.paused_position = 0.0;
        inner.current_file_path = None;
    }

    fn switch_device_inner(inner: &mut PlayerInner, device_name: &str) -> bool {
        let host = cpal::default_host();
        let device = match host
            .output_devices()
            .ok()
            .and_then(|mut devices| devices.find(|d| d.name().ok().as_deref() == Some(device_name)))
        {
            Some(d) => d,
            None => {
                error!("Audio device not found: {device_name}");
                return false;
            }
        };

        let (stream, handle) = match OutputStream::try_from_device(&device) {
            Ok(pair) => pair,
            Err(e) => {
                error!("Failed to create output stream for device {device_name}: {e}");
                return false;
            }
        };

        let was_paused = inner.status == PlayStatus::Paused;
        let file_path = inner.current_file_path.clone();

        if let Some(s) = inner.sink.take() {
            s.stop();
        }

        inner._stream = Some(stream);
        inner.stream_handle = Some(handle);

        if let Some(path) = file_path {
            if let Some(ref handle) = inner.stream_handle {
                let result = (|| -> Result<(), anyhow::Error> {
                    let file = File::open(&path)?;
                    let source = Decoder::new(BufReader::new(file))?;
                    let sink = Sink::try_new(handle)?;
                    sink.set_volume(inner.volume as f32 / 100.0);
                    if was_paused {
                        sink.pause();
                    }
                    sink.append(source);
                    inner.sink = Some(sink);
                    inner.status = if was_paused {
                        PlayStatus::Paused
                    } else {
                        PlayStatus::Playing
                    };
                    inner.play_start = Some(Instant::now());
                    inner.paused_position = 0.0;
                    Ok(())
                })();

                if let Err(e) = result {
                    error!("Failed to restart playback after device switch: {e}");
                    inner.sink = None;
                    inner.status = PlayStatus::Stopped;
                    inner.current_track_id = None;
                    inner.current_title = None;
                    inner.current_artist = None;
                    inner.current_duration = 0.0;
                    inner.play_start = None;
                    inner.paused_position = 0.0;
                    inner.current_file_path = None;
                    return false;
                }
            }
        } else {
            inner.sink = None;
        }

        true
    }

    fn state_inner(inner: &PlayerInner) -> PlayerStateEvent {
        let position = match inner.status {
            PlayStatus::Playing => {
                inner.paused_position
                    + inner
                        .play_start
                        .map(|s| s.elapsed().as_secs_f64())
                        .unwrap_or(0.0)
            }
            PlayStatus::Paused => inner.paused_position,
            PlayStatus::Stopped => 0.0,
        };
        PlayerStateEvent {
            status: match inner.status {
                PlayStatus::Playing => "playing".into(),
                PlayStatus::Paused => "paused".into(),
                PlayStatus::Stopped => "stopped".into(),
            },
            track_id: inner.current_track_id.clone(),
            track_title: inner.current_title.clone(),
            track_artist: inner.current_artist.clone(),
            album_id: inner.current_album_id.clone(),
            position_secs: position,
            duration_secs: inner.current_duration,
            volume: inner.volume,
        }
    }
}

impl Clone for Player {
    fn clone(&self) -> Self {
        Self {
            cmd_tx: self.cmd_tx.clone(),
        }
    }
}