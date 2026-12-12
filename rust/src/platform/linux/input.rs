//! Linux PulseAudio/PipeWire (parec) and deterministic PCM fixture adapters.
//! No process-global microphone or ASR objects; the typed client-core owns ASR.
use eframe::egui;
use iris_live_stt_application::Intent;
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_infrastructure::{AudioLevels, PcmResampler};
use std::{
    fs::File,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::Sender,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const RATE: u32 = 16_000;
const SAMPLES: usize = 1_280;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InputSource {
    Pulse,
    Tone,
    Pcm(PathBuf),
}

impl InputSource {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Pulse => "PulseAudio / PipeWire",
            Self::Tone => "1 kHz test signal",
            Self::Pcm(_) => "16 kHz PCM fixture",
        }
    }
}

#[derive(Default)]
pub struct Meter {
    peak: AtomicU32,
    rms: AtomicU32,
    clipped: AtomicU64,
    active: AtomicBool,
}

impl Meter {
    pub fn update(&self, value: AudioLevels) {
        self.peak.store(value.peak.to_bits(), Ordering::Release);
        self.rms.store(value.rms.to_bits(), Ordering::Release);
        self.clipped
            .fetch_add(u64::from(value.clipped), Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.peak.store(0, Ordering::Release);
        self.rms.store(0, Ordering::Release);
        self.clipped.store(0, Ordering::Release);
    }

    #[must_use]
    pub fn levels(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak.load(Ordering::Acquire)),
            f32::from_bits(self.rms.load(Ordering::Acquire)),
        )
    }

    #[must_use]
    pub fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
}

pub struct Capture {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    child: Option<Child>,
    meter: Arc<Meter>,
}

pub struct CaptureRequest {
    pub source: InputSource,
    pub client: ClientHandle,
    pub generation: u64,
    pub feed_asr: bool,
    pub meter: Arc<Meter>,
    pub repaint: egui::Context,
    pub errors: Sender<String>,
}

impl Capture {
    /// Start a real microphone, deterministic generator or raw fixture.
    /// # Errors
    /// Process spawn, input file or worker thread failed.
    pub fn start(request: CaptureRequest) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let mut child = None;
        let reader: Box<dyn Read + Send> = match &request.source {
            InputSource::Pulse => {
                let mut command = Command::new("parec");
                command.args(["--raw", "--format=s16le", "--rate=16000", "--channels=1"]);
                if let Some(source) = std::env::var_os("IRIS_PULSE_SOURCE") {
                    command.arg("--device").arg(source);
                }
                let mut process = command
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|error| format!("PulseAudio 'parec' unavailable: {error}"))?;
                let output = process.stdout.take().ok_or("Missing parec audio pipe")?;
                child = Some(process);
                Box::new(output)
            }
            InputSource::Tone => Box::new(ToneSource::default()),
            InputSource::Pcm(path) => {
                Box::new(File::open(path).map_err(|error| format!("PCM fixture: {error}"))?)
            }
        };
        request.meter.reset();
        request.meter.active.store(true, Ordering::Release);
        let active = Arc::clone(&stop);
        let meter = Arc::clone(&request.meter);
        let worker = thread::Builder::new()
            .name("iris-linux-audio".into())
            .spawn(move || capture_loop(reader, &active, &request))
            .map_err(|error| error.to_string());
        match worker {
            Ok(worker) => Ok(Self {
                stop,
                worker: Some(worker),
                child,
                meter,
            }),
            Err(error) => {
                if let Some(mut process) = child {
                    let _ = process.kill();
                    let _ = process.wait();
                }
                meter.active.store(false, Ordering::Release);
                Err(error)
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.meter.active.store(false, Ordering::Release);
        self.meter.reset();
    }
}

fn capture_loop(
    mut reader: Box<dyn Read + Send>,
    stop: &Arc<AtomicBool>,
    request: &CaptureRequest,
) {
    let Ok(mut resampler) = PcmResampler::new(RATE, 1) else {
        return;
    };
    let mut raw = [0_u8; SAMPLES * 2];
    let mut buffered = 0;
    while !stop.load(Ordering::Acquire) {
        match reader.read(&mut raw[buffered..]) {
            Ok(0) => {
                if buffered > 0 && buffered % 2 == 0 {
                    process_audio(&raw[..buffered], &mut resampler, request);
                } else if buffered > 0 {
                    report_error(request, "Incomplete PCM16 audio sample");
                    break;
                }
                finish_source(request);
                break;
            }
            Ok(read) => {
                buffered += read;
                if buffered == raw.len() {
                    process_audio(&raw, &mut resampler, request);
                    buffered = 0;
                }
            }
            Err(problem) => {
                if !stop.load(Ordering::Acquire) {
                    report_error(request, &format!("Audio input failed: {problem}"));
                }
                break;
            }
        }
    }
    request.meter.active.store(false, Ordering::Release);
    request.repaint.request_repaint();
}

fn report_error(request: &CaptureRequest, description: &str) {
    let _ = request.errors.send(description.to_owned());
    request.repaint.request_repaint();
}

fn finish_source(request: &CaptureRequest) {
    match &request.source {
        InputSource::Pcm(_) if request.feed_asr => {
            let _ = request
                .client
                .send(Intent::Finalize(iris_live_stt_domain::Owner::ActivityLive));
        }
        InputSource::Pcm(_) => {}
        InputSource::Pulse | InputSource::Tone => {
            report_error(request, "Live audio input stopped unexpectedly");
        }
    }
}

fn process_audio(raw: &[u8], resampler: &mut PcmResampler, request: &CaptureRequest) {
    let samples = raw
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let (packets, levels) =
        resampler.feed_normalized(&samples, |sample| f32::from(sample) / 32768.0);
    request.meter.update(levels);
    if request.feed_asr {
        for pcm in packets {
            let _ = request.client.send(Intent::Audio {
                generation: request.generation,
                pcm,
            });
        }
    }
    request.repaint.request_repaint();
}

#[derive(Default)]
pub struct ToneSource {
    position: u64,
}

// One full 1 kHz cycle at 16 kHz, half-scale PCM16.
const TONE_PERIOD: [i16; 16] = [
    0, 6270, 11585, 15136, 16384, 15136, 11585, 6270, 0, -6270, -11585, -15136, -16384, -15136,
    -11585, -6270,
];

impl Read for ToneSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        for pair in buf.chunks_exact_mut(2) {
            let index = usize::try_from(self.position % 16).unwrap_or_default();
            let sample = TONE_PERIOD[index];
            pair.copy_from_slice(&sample.to_le_bytes());
            self.position += 1;
        }
        thread::sleep(Duration::from_millis(80));
        Ok(buf.len())
    }
}

#[cfg(test)]
mod tests {
    use super::{Meter, PcmResampler, SAMPLES, ToneSource, process_audio};
    use std::{io::Read, sync::Arc};

    #[test]
    fn injected_pcm_reports_real_peak_and_rms() -> Result<(), String> {
        let mut tone = ToneSource::default();
        let mut data = [0_u8; SAMPLES * 2];
        tone.read_exact(&mut data)
            .map_err(|error| error.to_string())?;
        let mut resampler = PcmResampler::new(16_000, 1).map_err(|error| format!("{error:?}"))?;
        let meter = Arc::new(Meter::default());
        let (sender, _receiver) = std::sync::mpsc::channel();
        let client = iris_live_stt_client_core::ClientHandle::spawn(
            iris_live_stt_application::SpeechApplication::new(
                Box::new(FakeSpeech),
                Box::new(FakeSettings),
            )
            .map_err(|error| error.detail)?,
        )
        .map_err(|error| error.to_string())?;
        let request = super::CaptureRequest {
            source: super::InputSource::Tone,
            client,
            generation: 0,
            feed_asr: false,
            meter: Arc::clone(&meter),
            repaint: eframe::egui::Context::default(),
            errors: sender,
        };
        process_audio(&data, &mut resampler, &request);
        let (peak, rms) = meter.levels();
        assert!((peak - 0.5).abs() < 0.02);
        assert!((rms - 0.3535).abs() < 0.03);
        assert!(peak > rms && rms > 0.3);
        Ok(())
    }

    #[test]
    fn pcm_fixture_end_preserves_the_final_partial_buffer() -> Result<(), String> {
        use super::{CaptureRequest, InputSource, capture_loop};
        use std::{
            io::Cursor,
            path::PathBuf,
            sync::atomic::{AtomicBool, Ordering},
        };
        let mut bytes = vec![0_u8; 3_000];
        for (index, pair) in bytes.chunks_exact_mut(2).enumerate() {
            let sample = if index < 1_280 { 16_384_i16 } else { 8_192_i16 };
            pair.copy_from_slice(&sample.to_le_bytes());
        }
        let client = iris_live_stt_client_core::ClientHandle::spawn(
            iris_live_stt_application::SpeechApplication::new(
                Box::new(FakeSpeech),
                Box::new(FakeSettings),
            )
            .map_err(|error| error.detail)?,
        )
        .map_err(|error| error.to_string())?;
        let meter = Arc::new(Meter::default());
        meter.active.store(true, Ordering::Release);
        let (sender, errors) = std::sync::mpsc::channel();
        let request = CaptureRequest {
            source: InputSource::Pcm(PathBuf::from("fixture-only")),
            client,
            generation: 0,
            feed_asr: false,
            meter: Arc::clone(&meter),
            repaint: eframe::egui::Context::default(),
            errors: sender,
        };
        capture_loop(
            Box::new(Cursor::new(bytes)),
            &Arc::new(AtomicBool::new(false)),
            &request,
        );
        assert!(!meter.active());
        assert!(errors.try_recv().is_err());
        let (peak, rms) = meter.levels();
        assert!((peak - 0.25).abs() < 0.002, "{peak}");
        assert!((rms - 0.25).abs() < 0.002, "{rms}");
        Ok(())
    }

    struct FakeSpeech;
    impl iris_live_stt_application::SpeechPort for FakeSpeech {
        fn models(
            &self,
        ) -> Result<
            Vec<iris_live_stt_application::ModelDescriptor>,
            iris_live_stt_application::PortError,
        > {
            Ok(Vec::new())
        }
        fn languages(
            &self,
            _: &str,
        ) -> Result<
            Vec<iris_live_stt_domain::language::LanguageTag>,
            iris_live_stt_application::PortError,
        > {
            Ok(Vec::new())
        }
        fn start(
            &mut self,
            _: &str,
            _: &iris_live_stt_domain::language::LanguageSelection,
        ) -> Result<(), iris_live_stt_application::PortError> {
            Ok(())
        }
        fn push(
            &mut self,
            _: &[f32],
        ) -> Result<Vec<iris_live_stt_application::SpeechEvent>, iris_live_stt_application::PortError>
        {
            Ok(Vec::new())
        }
        fn finish(
            &mut self,
        ) -> Result<Vec<iris_live_stt_application::SpeechEvent>, iris_live_stt_application::PortError>
        {
            Ok(Vec::new())
        }
        fn clear_segment(&mut self) -> Result<(), iris_live_stt_application::PortError> {
            Ok(())
        }
    }
    struct FakeSettings;
    impl iris_live_stt_application::SettingsPort for FakeSettings {
        fn load(
            &self,
        ) -> Result<iris_live_stt_domain::settings::Settings, iris_live_stt_application::PortError>
        {
            Ok(iris_live_stt_domain::settings::Settings::default())
        }
        fn save(
            &mut self,
            _: &iris_live_stt_domain::settings::Settings,
        ) -> Result<(), iris_live_stt_application::PortError> {
            Ok(())
        }
    }
}
