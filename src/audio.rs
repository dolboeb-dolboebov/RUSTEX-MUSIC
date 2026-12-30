use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use eframe::egui;
use url::Url;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackSession, MediaPlaybackState, MediaPlayer},
    },
    core::HSTRING,
};

fn fade_gain(position: f64, duration: f64) -> f64 {
    let span = if duration > 0.0 {
        (duration / 2.0).min(3.0)
    } else {
        3.0
    };
    let remaining = if duration > 0.0 {
        duration - position
    } else {
        position
    };
    let x = (position.min(remaining) / span).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub struct Audio {
    gain: Option<std::sync::mpsc::Sender<(f64, bool)>>,
    mixer: Option<std::thread::JoinHandle<()>>,
    player: MediaPlayer,
    session: MediaPlaybackSession,
    outcome: Arc<AtomicU8>,
}

pub enum Outcome {
    Ended,
    Failed,
}

pub struct Progress {
    pub position: f64,
    pub duration: f64,
    pub can_seek: bool,
    pub busy: bool,
    pub advancing: bool,
}

const TICKS_PER_SECOND: f64 = 10_000_000.0;

impl Audio {
    pub fn open(
        url: &Url,
        volume: f64,
        fade: bool,
        ctx: &egui::Context,
    ) -> windows::core::Result<Self> {
        let player = MediaPlayer::new()?;
        let session = player.PlaybackSession()?;
        let mut audio = Self {
            gain: None,
            mixer: None,
            player,
            session,
            outcome: Arc::new(AtomicU8::new(0)),
        };
        audio.player.SetAutoPlay(false)?;
        audio.player.SetVolume(if fade { 0.0 } else { volume })?;

        let outcome = audio.outcome.clone();
        let repaint = ctx.clone();
        audio
            .player
            .MediaEnded(&TypedEventHandler::new(move |_, _| {
                outcome.store(1, Ordering::Release);
                repaint.request_repaint();
                Ok(())
            }))?;
        let outcome = audio.outcome.clone();
        let repaint = ctx.clone();
        audio
            .player
            .MediaFailed(&TypedEventHandler::new(move |_, _| {
                outcome.store(2, Ordering::Release);
                repaint.request_repaint();
                Ok(())
            }))?;
        let repaint = ctx.clone();
        audio
            .session
            .PlaybackStateChanged(&TypedEventHandler::new(move |_, _| {
                repaint.request_repaint();
                Ok(())
            }))?;

        let uri = Uri::CreateUri(&HSTRING::from(url.as_str()))?;
        let source = MediaSource::CreateFromUri(&uri)?;
        audio.player.SetSource(&source)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let output = audio.player.clone();
        let clock = audio.session.clone();
        audio.gain = Some(tx);
        // Use the media clock even when the window is minimized or playback stalls.
        audio.mixer = Some(std::thread::spawn(move || {
            let (mut level, mut enabled) = (volume, fade);
            let mut last = if fade { 0.0 } else { volume };
            loop {
                let gain = if enabled {
                    fade_gain(
                        clock.Position().map_or(0.0, seconds),
                        clock.NaturalDuration().map_or(0.0, seconds),
                    )
                } else {
                    1.0
                };
                let target = level * gain;
                if target != last && output.SetVolume(target).is_ok() {
                    last = target;
                }
                if enabled {
                    match rx.recv_timeout(std::time::Duration::from_millis(16)) {
                        Ok(pair) => (level, enabled) = pair,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(_) => break,
                    }
                } else if let Ok(pair) = rx.recv() {
                    (level, enabled) = pair;
                } else {
                    break;
                }
            }
        }));
        audio.player.Play()?;
        Ok(audio)
    }

    pub fn take_outcome(&self) -> Option<Outcome> {
        match self.outcome.swap(0, Ordering::AcqRel) {
            1 => Some(Outcome::Ended),
            2 => Some(Outcome::Failed),
            _ => None,
        }
    }

    pub fn progress(&self) -> Progress {
        let state = self.session.PlaybackState().ok();
        Progress {
            position: self.session.Position().map_or(0.0, seconds),
            duration: self.session.NaturalDuration().map_or(0.0, seconds),
            can_seek: self.session.CanSeek().unwrap_or(false),
            busy: matches!(
                state,
                Some(MediaPlaybackState::Opening | MediaPlaybackState::Buffering)
            ),
            advancing: state == Some(MediaPlaybackState::Playing),
        }
    }

    pub fn set_playing(&self, playing: bool) -> windows::core::Result<()> {
        if playing {
            self.player.Play()
        } else {
            self.player.Pause()
        }
    }

    pub fn set_volume(&self, volume: f64, fade: bool) -> Result<(), ()> {
        self.gain
            .as_ref()
            .ok_or(())?
            .send((volume, fade))
            .map_err(|_| ())
    }

    pub fn seek(&self, position: f64) -> windows::core::Result<()> {
        self.session.SetPosition(TimeSpan {
            Duration: (position.max(0.0) * TICKS_PER_SECOND) as i64,
        })
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.gain.take();
        if let Some(thread) = self.mixer.take() {
            let _ = thread.join();
        }
        let _ = self.player.Close();
    }
}

fn seconds(time: TimeSpan) -> f64 {
    time.Duration as f64 / TICKS_PER_SECOND
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    #[ignore = "requires Windows Media Foundation and an audio output"]
    fn plays_and_finishes_a_local_pcm_stream() {
        struct TestFile(PathBuf);
        impl Drop for TestFile {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        let file =
            TestFile(std::env::temp_dir().join(format!("rustik-audio-{}.wav", std::process::id())));
        let data_length = 8_000_u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&(36 + data_length).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes()); // PCM chunk size
        wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM encoding
        wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
        wav.extend_from_slice(&8_000_u32.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_length.to_le_bytes());
        wav.resize(44 + data_length as usize, 0);
        fs::write(&file.0, wav).unwrap();
        let url = Url::from_file_path(&file.0).unwrap();
        let audio = Audio::open(&url, 0.0, true, &egui::Context::default()).unwrap();

        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            match audio.take_outcome() {
                Some(Outcome::Ended) => {
                    assert!((audio.progress().duration - 1.0).abs() < 0.1);
                    return;
                }
                Some(Outcome::Failed) => {
                    panic!("Windows reported a media failure for the PCM fixture")
                }
                None => thread::sleep(Duration::from_millis(25)),
            }
        }
        panic!("Windows did not finish playing the PCM fixture");
    }
}

#[test]
fn three_second_fade() {
    for (p, g) in [
        (0., 0.),
        (1.5, 0.5),
        (3., 1.),
        (57., 1.),
        (58.5, 0.5),
        (60., 0.),
    ] {
        assert_eq!(fade_gain(p, 60.), g)
    }
    assert_eq!(fade_gain(1., 2.), 1.);
    assert_eq!(fade_gain(4., 0.), 1.);
}
