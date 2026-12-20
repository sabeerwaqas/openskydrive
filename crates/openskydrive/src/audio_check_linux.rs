//! Checks that CPAL can open the default Linux input and output devices.

use anyhow::Context;
use osd_engine::SAMPLE_RATE;
use std::io::Write;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

/// Opens both default streams briefly, discarding microphone samples rather than recording
/// or playing a test sound.
///
/// # Errors
/// Returns an actionable error if a default device cannot be opened.
pub fn run() -> anyhow::Result<()> {
    let captured_samples = Arc::new(AtomicUsize::new(0));
    let callback_samples = Arc::clone(&captured_samples);
    let audio = osd_audio::start(SAMPLE_RATE, false, move |samples| {
        callback_samples.fetch_add(samples.len(), Ordering::Relaxed);
    })
    .context("could not open the default CPAL microphone and speaker; check PipeWire/ALSA and microphone permissions")?;
    std::thread::sleep(Duration::from_millis(500));

    let mut output = std::io::stdout().lock();
    writeln!(output, "Default microphone and speaker streams opened through CPAL.")?;
    writeln!(
        output,
        "Microphone samples received: {} (sample contents discarded).",
        captured_samples.load(Ordering::Relaxed)
    )?;
    if audio.is_echo_cancelled() {
        writeln!(output, "Echo cancellation: available.")?;
    } else {
        writeln!(
            output,
            "Echo cancellation: unavailable on this Linux CPAL backend; speaker audio may be heard by the microphone."
        )?;
    }
    Ok(())
}
