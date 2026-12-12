//! Headless Linux audio probe: real PCM through production normalization and
//! optional serialized tinyasr use cases, with no GUI or system sound device.
use crate::input::{InputSource, ToneSource};
use iris_live_stt_application::{Intent, SpeechApplication};
use iris_live_stt_domain::Owner;
use iris_live_stt_infrastructure::{
    ModelDirectory, NativeRecognizer, PcmResampler, RedbSettingsStore,
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

pub fn run(source: &InputSource, transcribe: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (input, max_frames): (Box<dyn Read>, Option<u64>) = match source {
        InputSource::Tone => (Box::new(ToneSource::default()), Some(16_000)),
        InputSource::Pcm(path) => (Box::new(File::open(path)?), None),
        InputSource::Pulse => return run_live_input(),
    };
    let application = if transcribe {
        Some(create_application()?)
    } else {
        None
    };
    let result = analyze(input, max_frames, application)?;
    std::io::stdout().write_all(result.as_bytes())?;
    Ok(())
}

/// Capture one second from the default PulseAudio/PipeWire source without saving PCM.
/// # Errors
/// `parec` is missing, the source cannot be opened, or the stream ends before a frame.
pub fn run_live_input() -> Result<(), Box<dyn std::error::Error>> {
    let mut command = Command::new("parec");
    command.args(["--raw", "--format=s16le", "--rate=16000", "--channels=1"]);
    if let Some(source) = std::env::var_os("IRIS_PULSE_SOURCE") {
        command.arg("--device").arg(source);
    }
    let mut process = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let Some(output) = process.stdout.take() else {
        let _ = process.kill();
        let _ = process.wait();
        return Err("PulseAudio capture has no PCM output pipe".into());
    };
    let result = analyze(Box::new(output), Some(16_000), None);
    let _ = process.kill();
    let _ = process.wait();
    let result = result?;
    std::io::stdout().write_all(result.as_bytes())?;
    Ok(())
}

fn create_application() -> Result<SpeechApplication, Box<dyn std::error::Error>> {
    let home = std::env::var_os("IRIS_DATA_DIR").map_or_else(
        || PathBuf::from("/tmp/iris-live-linux-probe"),
        PathBuf::from,
    );
    fs::create_dir_all(&home)?;
    let models =
        std::env::var_os("IRIS_MODEL_DIR").map_or_else(|| home.join("models"), PathBuf::from);
    let engine =
        NativeRecognizer::new(ModelDirectory::new(models)).map_err(|error| error.detail)?;
    let settings =
        RedbSettingsStore::open(&home.join("settings.redb")).map_err(|error| error.detail)?;
    SpeechApplication::new(Box::new(engine), Box::new(settings))
        .map_err(|error| error.detail.into())
}

fn analyze(
    mut input: Box<dyn Read>,
    max_frames: Option<u64>,
    mut application: Option<SpeechApplication>,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut resampler =
        PcmResampler::new(16_000, 1).map_err(|error| format!("PCM format: {error:?}"))?;
    let generation = application
        .as_ref()
        .map_or(0, |app| app.snapshot().transcript.generation());
    if let Some(app) = &mut application {
        app.dispatch(Intent::Start(Owner::ActivityLive));
        require_capture(app)?;
    }
    let mut frames = 0_u64;
    let mut square_sum = 0.0_f64;
    let mut peak = 0.0_f32;
    let mut clipped = 0_u64;
    let mut raw = [0_u8; 2560];
    loop {
        let limit = max_frames.map_or(raw.len(), |maximum| {
            usize::try_from(maximum.saturating_sub(frames))
                .unwrap_or(usize::MAX)
                .saturating_mul(2)
        });
        let read_limit = limit.min(raw.len());
        if read_limit == 0 {
            break;
        }
        let count = input.read(&mut raw[..read_limit])?;
        if count == 0 {
            break;
        }
        if count % 2 != 0 {
            return Err("Incomplete signed PCM16 sample".into());
        }
        let samples = raw[..count]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        let (packets, levels) =
            resampler.feed_normalized(&samples, |value| f32::from(value) / 32768.0);
        peak = peak.max(levels.peak);
        square_sum += f64::from(levels.rms).powi(2) * f64::from(u32::try_from(samples.len())?);
        frames += u64::try_from(samples.len())?;
        clipped += u64::from(levels.clipped);
        if let Some(app) = &mut application {
            for pcm in packets {
                app.dispatch(Intent::Audio { generation, pcm });
            }
        }
        if max_frames.is_some_and(|maximum| frames >= maximum) {
            break;
        }
    }
    if frames == 0 {
        return Err("PCM source is empty".into());
    }
    let text = application.as_mut().map_or_else(String::new, |app| {
        app.dispatch(Intent::Finalize(Owner::ActivityLive));
        app.snapshot().transcript.committed().to_owned()
    });
    let rms = (square_sum / f64::from(u32::try_from(frames)?)).sqrt();
    Ok(format!(
        "Peak={peak:.5} RMS={rms:.5} Clipped={clipped} Samples={frames} Transcript={text:?}\n"
    ))
}

fn require_capture(app: &SpeechApplication) -> Result<(), Box<dyn std::error::Error>> {
    let snapshot = app.snapshot();
    if !matches!(
        snapshot.phase,
        iris_live_stt_domain::Phase::Capturing(Owner::ActivityLive)
    ) {
        return Err(snapshot
            .last_error
            .unwrap_or_else(|| "No active model".into())
            .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ToneSource, analyze};
    #[test]
    fn deterministic_probe_has_half_scale_peak_and_expected_rms()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = analyze(Box::new(ToneSource::default()), Some(16_000), None)?;
        assert!(result.contains("Peak=0.50000"), "{result}");
        assert!(result.contains("RMS=0.35354"), "{result}");
        assert!(result.contains("Samples=16000"), "{result}");
        Ok(())
    }
}
