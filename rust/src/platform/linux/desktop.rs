//! Linux composition root: real Rust ASR, persisted settings, shared egui UI.
use crate::input::{Capture, CaptureRequest, InputSource, Meter};
use eframe::egui;
use iris_live_stt_application::{Intent, SpeechApplication};
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_client_ui::{PlatformSlot, SpeechView};
use iris_live_stt_domain::{Owner, Phase, settings::Locale};
use iris_live_stt_infrastructure::{ModelDirectory, NativeRecognizer, RedbSettingsStore};
use iris_live_stt_presentation::{Controller, Screen};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

pub struct Options {
    pub source: InputSource,
    pub screen: Screen,
    pub preview: bool,
    pub screenshot: Option<PathBuf>,
}

/// Start the isolated Linux GUI without touching Windows/Android settings.
/// # Errors
/// No profile/model directory, corrupt settings, ASR worker or native window.
pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let root = linux_data_dir()?;
    fs::create_dir_all(&root)?;
    let models = env::var_os("IRIS_MODEL_DIR").map_or_else(|| root.join("models"), PathBuf::from);
    let model_dir = ModelDirectory::new(models);
    let engine = NativeRecognizer::new(model_dir.clone()).map_err(|error| error.detail)?;
    let settings =
        RedbSettingsStore::open(&root.join("settings.redb")).map_err(|error| error.detail)?;
    let application = SpeechApplication::new(Box::new(engine), Box::new(settings))
        .map_err(|error| error.detail)?;
    let client = ClientHandle::spawn(application)?;
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Iris Live")
            .with_inner_size([850.0, 670.0])
            .with_min_inner_size([440.0, 380.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Iris Live",
        native,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            let repaint = ctx.clone();
            let controller = Controller::new(
                Box::new(client.clone()),
                Arc::new(move || repaint.request_repaint()),
            )
            .map_err(|error| format!("Linux UI attachment: {error:?}"))?;
            Ok(Box::new(LinuxApp::new(
                SpeechView::new(&ctx, controller),
                client,
                model_dir,
                options,
                ctx,
            )))
        }),
    )?;
    Ok(())
}

fn linux_data_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(path) = env::var_os("IRIS_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(xdg).join("iris-live"));
    }
    let home = env::var_os("HOME").ok_or("HOME or IRIS_DATA_DIR must be set")?;
    Ok(PathBuf::from(home).join(".local/share/iris-live"))
}

struct LinuxApp {
    view: SpeechView,
    client: ClientHandle,
    models: ModelDirectory,
    source: InputSource,
    meter: Arc<Meter>,
    capture: Option<Capture>,
    capture_asr: bool,
    preview: bool,
    errors_tx: Sender<String>,
    errors_rx: Receiver<String>,
    message: Option<String>,
    model_path: String,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    frame_index: u32,
    repaint: egui::Context,
}

impl LinuxApp {
    fn new(
        view: SpeechView,
        client: ClientHandle,
        models: ModelDirectory,
        options: Options,
        repaint: egui::Context,
    ) -> Self {
        let (errors_tx, errors_rx) = mpsc::channel();
        let mut view = view;
        view.set_screen(options.screen);
        Self {
            view,
            client,
            models,
            source: options.source,
            meter: Arc::new(Meter::default()),
            capture: None,
            capture_asr: false,
            preview: options.preview,
            errors_tx,
            errors_rx,
            message: None,
            model_path: String::new(),
            screenshot: options.screenshot,
            screenshot_requested: false,
            frame_index: 0,
            repaint,
        }
    }

    fn reconcile_audio(&mut self) {
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        let recording = matches!(snapshot.phase, Phase::Capturing(Owner::ActivityLive));
        let settings_visible = self.view.screen() == Screen::Settings;
        if snapshot.phase != Phase::Idle || !settings_visible {
            self.preview = false;
        }
        let active =
            recording || (self.preview && settings_visible && snapshot.phase == Phase::Idle);
        if self.capture.is_some() && (!active || self.capture_asr != recording) {
            self.capture = None;
        }
        if active && self.capture.is_none() {
            let request = CaptureRequest {
                source: self.source.clone(),
                client: self.client.clone(),
                generation: snapshot.transcript.generation(),
                feed_asr: recording,
                meter: Arc::clone(&self.meter),
                repaint: self.repaint.clone(),
                errors: self.errors_tx.clone(),
            };
            match Capture::start(request) {
                Ok(capture) => {
                    self.capture_asr = recording;
                    self.capture = Some(capture);
                }
                Err(error) => self.fail_audio(error, recording),
            }
        }
        while let Ok(error) = self.errors_rx.try_recv() {
            self.fail_audio(error, recording);
        }
    }

    fn fail_audio(&mut self, error: String, recording: bool) {
        self.capture = None;
        self.preview = false;
        self.message = Some(error.clone());
        if recording {
            let _ = self.client.send(Intent::CaptureFailed(error));
        }
    }

    fn request_capture(&mut self, ctx: &egui::Context) {
        if self.screenshot_requested || self.frame_index < 3 {
            return;
        }
        let Some(path) = self.screenshot.take() else {
            return;
        };
        self.screenshot_requested = true;
        let ctx = ctx.clone();
        ctx.clone().request_screenshot(move |shot| {
            let rgba = shot
                .pixels
                .iter()
                .flat_map(egui::Color32::to_array)
                .collect::<Vec<_>>();
            let result = image::save_buffer(
                &path,
                &rgba,
                u32::try_from(shot.size[0]).unwrap_or_default(),
                u32::try_from(shot.size[1]).unwrap_or_default(),
                image::ColorType::Rgba8,
            );
            if let Err(error) = result {
                let _ = std::io::stderr().write_fmt(format_args!("Screenshot: {error}\n"));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        });
    }
}

pub struct LinuxChrome<'a> {
    pub client: &'a ClientHandle,
    pub models: &'a ModelDirectory,
    pub source: &'a mut InputSource,
    pub meter: &'a Arc<Meter>,
    pub capture: &'a mut Option<Capture>,
    pub preview: &'a mut bool,
    pub message: &'a mut Option<String>,
    pub model_path: &'a mut String,
}

impl LinuxChrome<'_> {
    fn microphone(&mut self, ui: &mut egui::Ui) {
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        let russian = snapshot.settings.locale == Locale::Russian;
        let idle = snapshot.phase == Phase::Idle;
        self.source_picker(ui, idle);
        self.preview_button(ui, russian, idle);
        self.meter_view(ui, russian, snapshot.settings.microphone_meter);
    }

    fn source_picker(&mut self, ui: &mut egui::Ui, idle: bool) {
        ui.label(self.source.name());
        ui.add_enabled_ui(idle && !*self.preview, |ui| {
            egui::ComboBox::from_id_salt("iris-linux-audio-source")
                .selected_text(self.source.name())
                .show_ui(ui, |choices| {
                    choices.selectable_value(
                        self.source,
                        InputSource::Pulse,
                        "PulseAudio / PipeWire",
                    );
                    choices.selectable_value(self.source, InputSource::Tone, "1 kHz test signal");
                });
        });
    }

    fn preview_button(&mut self, ui: &mut egui::Ui, russian: bool, idle: bool) {
        let title = match (*self.preview, russian) {
            (true, true) => "Остановить проверку микрофона",
            (true, false) => "Stop input preview",
            (false, true) => "Проверить уровень микрофона",
            (false, false) => "Preview input levels",
        };
        if ui.add_enabled(idle, egui::Button::new(title)).clicked() {
            *self.preview = !*self.preview;
            if !*self.preview {
                *self.capture = None;
            }
        }
    }

    fn meter_view(&self, ui: &mut egui::Ui, russian: bool, show_meter: bool) {
        let (peak, rms) = self.meter.levels();
        let file_finished =
            *self.preview && !self.meter.active() && matches!(self.source, InputSource::Pcm(_));
        if self.meter.active() || file_finished {
            if file_finished {
                ui.weak(if russian {
                    "PCM-файл завершён. Показаны последние уровни."
                } else {
                    "PCM file finished. Showing last measured levels."
                });
            }
            ui.label(format!("Peak {peak:.3} · RMS {rms:.3}"));
            ui.add(egui::ProgressBar::new(peak).desired_width(ui.available_width().min(330.0)));
            ui.add(egui::ProgressBar::new(rms).desired_width(ui.available_width().min(330.0)));
        } else if show_meter {
            ui.weak(if russian {
                "Нажмите «Проверить уровень микрофона» — без начала диктовки."
            } else {
                "Use Preview input levels without starting dictation."
            });
        }
        if let Some(problem) = &self.message {
            ui.colored_label(egui::Color32::from_rgb(225, 105, 107), problem);
        }
    }

    fn model_import(&mut self, ui: &mut egui::Ui) {
        ui.label("Model file (.tzf / silero_vad.onnx)");
        ui.add(
            egui::TextEdit::singleline(self.model_path)
                .hint_text("/path/to/en-ru-uk.tzf")
                .desired_width(ui.available_width().min(420.0)),
        );
        let idle = self
            .client
            .snapshot()
            .is_some_and(|s| s.phase == Phase::Idle);
        if ui
            .add_enabled(idle, egui::Button::new("Import from file"))
            .clicked()
        {
            *self.message = Some(match self.models.import_file(Path::new(&self.model_path)) {
                Ok(name) => {
                    let _ = self.client.send(Intent::RefreshModels);
                    format!("Imported {name}")
                }
                Err(error) => error.detail,
            });
        }
        if let Some(message) = &self.message {
            ui.label(message);
        }
    }

    pub fn slot(&mut self, slot: PlatformSlot, ui: &mut egui::Ui) {
        match slot {
            PlatformSlot::ModelImport => self.model_import(ui),
            PlatformSlot::Microphone => self.microphone(ui),
            PlatformSlot::Updates => {
                ui.weak("Linux developer build: no Linux update feed or installer.");
            }
        }
    }
}

impl eframe::App for LinuxApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.reconcile_audio();
        let mut chrome = LinuxChrome {
            client: &self.client,
            models: &self.models,
            source: &mut self.source,
            meter: &self.meter,
            capture: &mut self.capture,
            preview: &mut self.preview,
            message: &mut self.message,
            model_path: &mut self.model_path,
        };
        self.view
            .ui_with(ui, &mut |slot, content| chrome.slot(slot, content));
        self.frame_index = self.frame_index.saturating_add(1);
        self.request_capture(ui.ctx());
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if self.capture.is_some() {
                40
            } else {
                100
            }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.capture = None;
        self.view.close();
    }
}
