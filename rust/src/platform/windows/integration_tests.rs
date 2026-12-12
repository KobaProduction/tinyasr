//! Explicit hardware acceptance of the complete Windows microphone -> ASR path.
//! No recording is written or uploaded. This test is intentionally ignored by CI.
use crate::audio::{CaptureMonitor, MicStream};
use iris_live_stt_application::{Intent, Snapshot, SpeechApplication};
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_domain::{Owner, Phase};
use iris_live_stt_infrastructure::{ModelDirectory, NativeRecognizer, RedbSettingsStore};
use std::{
    env, fs,
    sync::{Arc, atomic::AtomicU64, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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

fn temp_settings_file() -> Result<std::path::PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let directory = env::temp_dir().join(format!("iris-asr-mic-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.join("settings.redb"))
}

#[test]
#[ignore = "requires real Windows microphone and verified pinned TZF3 models"]
fn live_microphone_reaches_rust_tinyasr_without_storing_audio() -> Result<(), String> {
    let folder = env::var_os("IRIS_MODEL_DIR")
        .ok_or("IRIS_MODEL_DIR is required for hardware acceptance")?;
    let engine =
        NativeRecognizer::new(ModelDirectory::new(folder)).map_err(|error| error.detail)?;
    let settings = temp_settings_file()?;
    let store = RedbSettingsStore::open(&settings).map_err(|error| error.detail)?;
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
    let started = Instant::now();
    let mut processed_pcm = false;
    while started.elapsed() < Duration::from_secs(8) {
        thread::sleep(Duration::from_millis(100));
        if let Some(snapshot) = client.snapshot() {
            if let Some(problem) = snapshot.last_error {
                return Err(format!("ASR processing failed: {problem}"));
            }
            if snapshot.revision > first.revision {
                processed_pcm = true;
                break;
            }
        }
    }
    drop(mic);
    if let Ok(problem) = errors_rx.try_recv() {
        return Err(format!("WASAPI capture failed: {problem}"));
    }
    if !processed_pcm {
        return Err("WASAPI samples never reached the ASR worker".into());
    }
    client
        .send(Intent::Stop(Owner::ActivityLive))
        .map_err(|error| format!("ASR stop rejected: {error:?}"))?;
    let _finished = await_phase(&client, Phase::Idle)?;
    client.shutdown();
    drop(client);
    if let Some(parent) = settings.parent() {
        fs::remove_dir_all(parent).map_err(|error| error.to_string())?;
    }
    Ok(())
}
