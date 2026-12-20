//! Local speech input and output for Linux OpenCode sessions.

use anyhow::{Context, bail};
use osd_audio::Resampler;
use osd_engine::SAMPLE_RATE;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TrySendError};
use std::time::Duration;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en.bin";
const MODEL_SHA256: &str = "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002";
const MODEL_NAME: &str = "ggml-base.en.bin";
const VOICE_THRESHOLD: f32 = 480.0;
const PRE_ROLL_SAMPLES: usize = SAMPLE_RATE as usize / 4;
const END_SILENCE_SAMPLES: usize = SAMPLE_RATE as usize * 3 / 4;
const MAX_UTTERANCE_SAMPLES: usize = SAMPLE_RATE as usize * 30;
const MIN_UTTERANCE_SAMPLES: usize = SAMPLE_RATE as usize / 4;
const AUDIO_QUEUE_CHUNKS: usize = 300;

pub(super) struct VoiceInput {
    _audio: osd_audio::AudioIo,
    receiver: Receiver<Vec<i16>>,
    listening: Arc<AtomicBool>,
    _context: WhisperContext,
    state: whisper_rs::WhisperState,
}

impl VoiceInput {
    pub(super) fn new() -> anyhow::Result<Self> {
        check_speech_dispatcher()?;
        let model_path = ensure_model()?;
        eprintln!("Loading the local speech model...");
        let context = WhisperContext::new_with_params(&model_path, WhisperContextParameters::default())
            .context("could not load the local Whisper speech model")?;
        let state = context.create_state().context("could not initialize local speech recognition")?;

        let (sender, receiver) = mpsc::sync_channel(AUDIO_QUEUE_CHUNKS);
        let listening = Arc::new(AtomicBool::new(false));
        let callback_listening = Arc::clone(&listening);
        let audio = osd_audio::start(SAMPLE_RATE, false, move |samples| {
            if callback_listening.load(Ordering::Relaxed) {
                match sender.try_send(samples) {
                    Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
                }
            }
        })
        .context("could not start microphone; check PipeWire/ALSA and microphone permissions")?;

        Ok(Self { _audio: audio, receiver, listening, _context: context, state })
    }

    pub(super) fn set_listening(&self, listening: bool) {
        self.listening.store(listening, Ordering::SeqCst);
    }

    pub(super) fn discard_pending_audio(&self) {
        while self.receiver.try_recv().is_ok() {}
    }

    pub(super) fn listen_for_transcript(&mut self, stopping: &AtomicBool) -> anyhow::Result<Option<String>> {
        let mut detector = VoiceActivityDetector::default();
        while !stopping.load(Ordering::SeqCst) {
            let samples = match self.receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(samples) => samples,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("microphone audio stream stopped unexpectedly");
                }
            };
            if let Some(utterance) = detector.push(&samples)
                && utterance.len() >= MIN_UTTERANCE_SAMPLES
            {
                self.set_listening(false);
                self.discard_pending_audio();
                let transcript = self.transcribe(&utterance)?;
                if !transcript.trim().is_empty() {
                    return Ok(Some(transcript.trim().to_owned()));
                }
                eprintln!("I didn't catch that. Listening again...");
                detector = VoiceActivityDetector::default();
            }
        }
        Ok(None)
    }

    fn transcribe(&mut self, samples: &[i16]) -> anyhow::Result<String> {
        let input: Vec<f32> = samples.iter().map(|sample| f32::from(*sample) / 32_768.0).collect();
        let mut resampler = Resampler::new(SAMPLE_RATE, 16_000);
        let audio = resampler.process(&input);
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some("en"));
        params.set_n_threads(
            std::thread::available_parallelism().map_or(2, |threads| threads.get().min(4)) as i32
        );
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        self.state.full(params, &audio).context("local speech recognition failed")?;
        Ok(self.state.as_iter().map(|segment| segment.to_string()).collect::<String>())
    }
}

pub(super) fn speak(text: &str) -> anyhow::Result<()> {
    let text: String = text.chars().filter(|character| !character.is_control()).collect();
    if text.trim().is_empty() {
        return Ok(());
    }
    let mut child = Command::new("spd-say")
        .args(["--wait", "--application-name", "OpenSkyDrive", "--pipe-mode"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .context("Speech Dispatcher was not found; install it with `sudo apt install speech-dispatcher`")?;
    let write_result =
        child.stdin.take().context("could not open Speech Dispatcher input")?.write_all(text.as_bytes());
    let status = child.wait().context("could not wait for Speech Dispatcher")?;
    write_result.context("could not send the response to local speech output")?;
    if !status.success() {
        bail!(
            "Speech Dispatcher could not speak the response (status {status}). Check that the desktop audio service is available."
        );
    }
    Ok(())
}

fn check_speech_dispatcher() -> anyhow::Result<()> {
    let output = Command::new("spd-say")
        .arg("--version")
        .output()
        .context("Speech Dispatcher was not found; install it with `sudo apt install speech-dispatcher`")?;
    if !output.status.success() {
        bail!("Speech Dispatcher could not report its version; check the installation and retry.");
    }
    Ok(())
}

fn ensure_model() -> anyhow::Result<PathBuf> {
    let directory = model_directory()?;
    fs::create_dir_all(&directory).context("could not create the local speech-model cache")?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
        .context("could not restrict local speech-model cache permissions")?;
    let model_path = directory.join(MODEL_NAME);
    if model_path.exists() {
        verify_model(&model_path)?;
        return Ok(model_path);
    }

    eprintln!("Downloading the local English speech model (~148 MB; this happens once)...");
    let partial_path = directory.join(format!(".{MODEL_NAME}.part-{}", std::process::id()));
    let partial = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&partial_path)
        .context("could not create a private temporary speech-model file")?;
    drop(partial);

    let download = match Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--retry",
            "3",
            "--connect-timeout",
            "15",
            "--max-time",
            "1800",
            "--progress-bar",
            "--output",
        ])
        .arg(&partial_path)
        .arg(MODEL_URL)
        .status()
    {
        Ok(status) => status,
        Err(error) => {
            remove_partial(&partial_path);
            return Err(error).context("curl is required to download the local speech model");
        }
    };
    if !download.success() {
        remove_partial(&partial_path);
        bail!("speech-model download failed (status {download}); check your network connection and retry");
    }
    if let Err(error) = verify_model(&partial_path) {
        remove_partial(&partial_path);
        return Err(error).context("downloaded speech model failed its SHA-256 integrity check");
    }
    if let Err(error) = fs::rename(&partial_path, &model_path) {
        remove_partial(&partial_path);
        return Err(error).context("could not install the verified local speech model");
    }
    Ok(model_path)
}

fn model_directory() -> anyhow::Result<PathBuf> {
    model_directory_from(
        std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn model_directory_from(cache_home: Option<PathBuf>, home: Option<PathBuf>) -> anyhow::Result<PathBuf> {
    if let Some(cache_home) = cache_home
        && cache_home.is_absolute()
    {
        return Ok(cache_home.join("openskydrive").join("models"));
    }
    let home = home.context("neither XDG_CACHE_HOME nor HOME is available")?;
    Ok(home.join(".cache/openskydrive/models"))
}

fn verify_model(path: &std::path::Path) -> anyhow::Result<()> {
    verify_sha256(path, MODEL_SHA256)
}

fn verify_sha256(path: &std::path::Path, expected: &str) -> anyhow::Result<()> {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .context("sha256sum is required to verify the local speech model")?;
    if !output.status.success() {
        bail!("could not verify the local speech model at {}", path.display());
    }
    let digest = String::from_utf8(output.stdout)
        .context("sha256sum returned invalid text")?
        .split_ascii_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    if digest != expected {
        bail!("file at {} has an unexpected SHA-256", path.display());
    }
    Ok(())
}

fn remove_partial(path: &std::path::Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        eprintln!("Could not remove incomplete speech model {}: {error}", path.display());
    }
}

#[derive(Default)]
struct VoiceActivityDetector {
    pre_roll: VecDeque<i16>,
    utterance: Vec<i16>,
    silence_samples: usize,
    in_utterance: bool,
}

impl VoiceActivityDetector {
    fn push(&mut self, samples: &[i16]) -> Option<Vec<i16>> {
        if samples.is_empty() {
            return None;
        }
        let voiced = rms(samples) >= VOICE_THRESHOLD;
        if !self.in_utterance {
            if voiced {
                self.utterance.extend(self.pre_roll.drain(..));
                self.utterance.extend_from_slice(samples);
                self.in_utterance = true;
            } else {
                self.pre_roll.extend(samples);
                while self.pre_roll.len() > PRE_ROLL_SAMPLES {
                    self.pre_roll.pop_front();
                }
            }
            return None;
        }

        self.utterance.extend_from_slice(samples);
        if voiced {
            self.silence_samples = 0;
        } else {
            self.silence_samples += samples.len();
        }
        if self.silence_samples >= END_SILENCE_SAMPLES {
            let trailing_silence = self.silence_samples.saturating_sub(SAMPLE_RATE as usize / 5);
            self.utterance.truncate(self.utterance.len().saturating_sub(trailing_silence));
            return Some(self.reset());
        }
        if self.utterance.len() >= MAX_UTTERANCE_SAMPLES {
            return Some(self.reset());
        }
        None
    }

    fn reset(&mut self) -> Vec<i16> {
        self.pre_roll.clear();
        self.silence_samples = 0;
        self.in_utterance = false;
        std::mem::take(&mut self.utterance)
    }
}

fn rms(samples: &[i16]) -> f32 {
    let sum = samples.iter().map(|sample| f32::from(*sample).powi(2)).sum::<f32>();
    (sum / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_activity_requires_sustained_speech_then_silence() {
        let mut detector = VoiceActivityDetector::default();
        assert!(detector.push(&[0; 480]).is_none());
        for _ in 0..4 {
            assert!(detector.push(&[2_000; 480]).is_none());
        }
        for _ in 0..40 {
            if let Some(utterance) = detector.push(&[0; 480]) {
                assert!(utterance.len() >= MIN_UTTERANCE_SAMPLES);
                assert!(utterance.iter().any(|sample| *sample > 0));
                return;
            }
        }
        panic!("silence did not end the utterance");
    }

    #[test]
    fn quiet_noise_does_not_start_a_transcription() {
        let mut detector = VoiceActivityDetector::default();
        for _ in 0..100 {
            assert!(detector.push(&[100; 480]).is_none());
        }
        assert!(!detector.in_utterance);
        assert!(detector.pre_roll.len() <= PRE_ROLL_SAMPLES);
    }

    #[test]
    fn local_model_cache_uses_xdg_cache_when_absolute() {
        assert_eq!(
            model_directory_from(
                Some(PathBuf::from("/tmp/osd-cache-test")),
                Some(PathBuf::from("/home/test"))
            )
            .expect("cache path"),
            PathBuf::from("/tmp/osd-cache-test/openskydrive/models")
        );
        assert_eq!(
            model_directory_from(Some(PathBuf::from("relative")), Some(PathBuf::from("/home/test")))
                .expect("home fallback"),
            PathBuf::from("/home/test/.cache/openskydrive/models")
        );
    }

    #[test]
    fn downloaded_models_must_match_the_expected_sha256() {
        let path = std::env::temp_dir().join(format!(
            "openskydrive-model-checksum-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .expect("temporary checksum file");
        file.write_all(b"abc").expect("write fixture");
        drop(file);
        assert!(
            verify_sha256(&path, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").is_ok()
        );
        assert!(verify_sha256(&path, "incorrect").is_err());
        fs::remove_file(path).expect("remove temporary checksum file");
    }
}
