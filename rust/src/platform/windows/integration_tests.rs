//! Explicit hardware acceptance of the complete Windows microphone -> ASR path.
//! No recording is written or uploaded. This test is intentionally ignored by CI.
use crate::audio::{CaptureMonitor, MicStream};
use iris_live_stt_application::{
    Intent, ModelDescriptor, PortError, Snapshot, SpeechApplication, SpeechEvent, SpeechPort,
};
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_domain::{
    Owner, Phase,
    language::{LanguageSelection, LanguageTag},
};
use iris_live_stt_infrastructure::{ModelDirectory, NativeRecognizer, RedbSettingsStore};
use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

fn await_phase(client: &ClientHandle, wanted: Phase) -> Result<Snapshot, String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(snapshot) = client.snapshot() {
            if snapshot.phase == wanted {
                return Ok(snapshot);
            }
            if let Some(problem) = snapshot.last_error {
                return Err(problem);
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("ASR session did not reach phase {wanted:?}"))
}

struct CountingRecognizer {
    inner: NativeRecognizer,
    processed_packets: Arc<AtomicU64>,
}

impl SpeechPort for CountingRecognizer {
    fn models(&self) -> Result<Vec<ModelDescriptor>, PortError> {
        self.inner.models()
    }

    fn languages(&self, model: &str) -> Result<Vec<LanguageTag>, PortError> {
        self.inner.languages(model)
    }

    fn start(&mut self, model: &str, languages: &LanguageSelection) -> Result<(), PortError> {
        self.inner.start(model, languages)
    }

    fn push(&mut self, pcm_16k_mono: &[f32]) -> Result<Vec<SpeechEvent>, PortError> {
        let events = self.inner.push(pcm_16k_mono)?;
        self.processed_packets.fetch_add(1, Ordering::Release);
        Ok(events)
    }

    fn finish(&mut self) -> Result<Vec<SpeechEvent>, PortError> {
        self.inner.finish()
    }

    fn clear_segment(&mut self) -> Result<(), PortError> {
        self.inner.clear_segment()
    }
}

#[test]
#[ignore = "requires real Windows microphone and verified pinned TZF3 models"]
fn live_microphone_reaches_rust_tinyasr_without_storing_audio() -> Result<(), String> {
    let folder = env::var_os("IRIS_MODEL_DIR")
        .ok_or("IRIS_MODEL_DIR is required for hardware acceptance")?;
    let processed_packets = Arc::new(AtomicU64::new(0));
    let engine =
        NativeRecognizer::new(ModelDirectory::new(folder)).map_err(|error| error.detail)?;
    let engine = CountingRecognizer {
        inner: engine,
        processed_packets: processed_packets.clone(),
    };
    let settings_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let store = RedbSettingsStore::open(&settings_dir.path().join("settings.redb"))
        .map_err(|error| error.detail)?;
    let app =
        SpeechApplication::new(Box::new(engine), Box::new(store)).map_err(|error| error.detail)?;
    if app.snapshot().selected_model.as_deref() != Some("en-ru-uk") {
        return Err("The pinned EN/RU/UK model was not selected".into());
    }
    let client = ClientHandle::spawn(app).map_err(|error| error.to_string())?;
    client
        .send(Intent::Start(Owner::ActivityLive))
        .map_err(|error| format!("ASR start rejected: {error:?}"))?;
    let first = await_phase(&client, Phase::Capturing(Owner::ActivityLive))?;
    let (errors_tx, errors_rx) = mpsc::channel();
    let mic = MicStream::open(
        client.clone(),
        Arc::new(AtomicU64::new(first.transcript.generation())),
        errors_tx,
        Arc::new(|| {}),
        Arc::new(CaptureMonitor::default()),
        None,
        true,
    )?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while processed_packets.load(Ordering::Acquire) == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
        if let Some(problem) = client.snapshot().and_then(|snapshot| snapshot.last_error) {
            return Err(format!("ASR processing failed: {problem}"));
        }
    }
    drop(mic);
    if let Ok(problem) = errors_rx.try_recv() {
        return Err(format!("WASAPI capture failed: {problem}"));
    }
    if processed_packets.load(Ordering::Acquire) == 0 {
        return Err("WASAPI PCM never reached NativeRecognizer::push".into());
    }
    client
        .send(Intent::Stop(Owner::ActivityLive))
        .map_err(|error| format!("ASR stop rejected: {error:?}"))?;
    let _finished = await_phase(&client, Phase::Idle)?;
    client.shutdown();
    drop(client);
    Ok(())
}
