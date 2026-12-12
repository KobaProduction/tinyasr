//! Blazer-style eframe shell: one Rust core, one egui view, Windows WASAPI.
use crate::{
    audio::{CaptureMonitor, MicStream},
    desktop_chrome::DesktopChrome,
    dictation_panel,
    hotkey::{HotkeyAction, HotkeyListener},
    input_writer::{Command as EditorCommand, Event as EditorEvent, InputWriter},
    model_downloads::ModelDownloads,
    tray::{Action as TrayAction, Tray},
    updates::WindowsUpdater,
    voice_metrics::VoiceTelemetry,
    window_chrome,
};
use eframe::egui;
use iris_live_stt_application::{Intent, SpeechApplication};
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_client_ui::SpeechView;
use iris_live_stt_domain::{Owner, Phase};
use iris_live_stt_infrastructure::{
    DecoderActivity, ModelDirectory, NativeRecognizer, RedbSettingsStore,
};
use iris_live_stt_presentation::{Controller, Screen};
use iris_live_stt_windows_installer::{InstalledIdentity, META, load};
use std::{
    collections::VecDeque,
    env,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

pub fn run(background: bool) -> Result<(), Box<dyn std::error::Error>> {
    let data = app_data_dir()?;
    let executable = env::current_exe()?;
    let program_dir = executable
        .parent()
        .ok_or("Windows executable directory is missing")?;
    let close_signal = program_dir.join(".iris-maintenance-close");
    let bundled = program_dir.join("models");
    let models = ModelDirectory::new(data.join("models")).with_fallback(bundled);
    let model_activity = Arc::new(DecoderActivity::default());
    let decoder = NativeRecognizer::monitored(models.clone(), model_activity.clone())
        .map_err(|error| error.detail)?;
    let store =
        RedbSettingsStore::open(&data.join("settings.redb")).map_err(|error| error.detail)?;
    let application =
        SpeechApplication::new(Box::new(decoder), Box::new(store)).map_err(|error| error.detail)?;
    let client = ClientHandle::spawn(application)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("iris-live")
            .with_inner_size([850.0, 670.0])
            // Koba PC Manager's 440-point minimum protects native Windows
            // chrome, while the shared view also handles narrower previews.
            .with_min_inner_size([440.0, 380.0])
            .with_decorations(false)
            .with_visible(!background),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Iris Live",
        options,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            let notifier = Arc::new(move || ctx.request_repaint());
            let controller = Controller::new(Box::new(client.clone()), notifier)
                .map_err(|error| format!("Failed to attach to speech core: {error:?}"))?;
            Ok(Box::new(DesktopApp::new(
                SpeechView::new(&creation.egui_ctx, controller),
                client,
                creation.egui_ctx.clone(),
                models,
                close_signal,
                program_dir,
                model_activity,
            )?))
        }),
    )?;
    Ok(())
}

fn app_data_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Debug desktop runs can use an isolated profile without touching the
    // installed Stable/Nightly settings or model directory.
    #[cfg(debug_assertions)]
    if let Some(path) = env::var_os("IRIS_DEV_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    let root = env::var_os("LOCALAPPDATA").ok_or("Windows LOCALAPPDATA is not configured")?;
    let binary = env::current_exe()?;
    let directory = binary
        .parent()
        .ok_or("Windows executable directory is missing")?;
    let identity_file = directory.join(META);
    let channel = if identity_file.exists() {
        let identity: InstalledIdentity = load(&identity_file)?;
        identity.validate()?;
        Some(identity.channel)
    } else {
        None
    };
    Ok(PathBuf::from(root)
        .join("Koba Production")
        .join(data_subdir(channel.as_deref())))
}

fn data_subdir(channel: Option<&str>) -> &'static str {
    if channel == Some("nightly") {
        "Iris Live Nightly"
    } else {
        "Iris Live"
    }
}

// Group state flags by their owner to avoid independent booleans in the
// platform composition root. Each group represents one lifecycle boundary.
#[derive(Default)]
struct WindowLifecycle {
    had_focus: bool,
    voice_palette: bool,
    exit_requested: bool,
}

#[derive(Default)]
struct EditorAttachment {
    input_ready: bool,
    pending_capture: bool,
    needs_retarget: bool,
}

#[derive(Default)]
struct StartTransition {
    pending_start: bool,
    stop_after_start: bool,
}

#[derive(Default)]
struct SessionTransition {
    pause_pending: bool,
    pending_stop: bool,
}

#[derive(Default)]
struct LanguageEditor {
    language_editor_open: bool,
    resume_after_language_edit: bool,
}

struct DesktopApp {
    view: SpeechView,
    client: ClientHandle,
    capture: Option<MicStream>,
    generation: Arc<AtomicU64>,
    errors: Receiver<String>,
    errors_tx: mpsc::Sender<String>,
    repaint: egui::Context,
    window: WindowLifecycle,
    microphone_name: String,
    monitor: Arc<CaptureMonitor>,
    preview_input: bool,
    capture_feed_asr: bool,
    microphone_error: Option<String>,
    voice_metrics: VoiceTelemetry,
    model_activity: Arc<DecoderActivity>,
    model_dir: ModelDirectory,
    import_notice: Option<String>,
    microphones: Vec<String>,
    hotkey: Option<HotkeyListener>,
    hotkey_error: Option<String>,
    input: InputWriter,
    editor: EditorAttachment,
    retry_after: Option<Instant>,
    last_sent_text: Option<u64>,
    last_delivered_text: Option<u64>,
    languages: LanguageEditor,
    starting: StartTransition,
    session_transition: SessionTransition,
    palette_tx: Sender<dictation_panel::Action>,
    palette_rx: Receiver<dictation_panel::Action>,
    waveform: VecDeque<f32>,
    tray: Tray,
    close_signal: PathBuf,
    updater: WindowsUpdater,
    downloads: ModelDownloads,
}

impl DesktopApp {
    fn new(
        view: SpeechView,
        client: ClientHandle,
        repaint: egui::Context,
        model_dir: ModelDirectory,
        close_signal: PathBuf,
        program_dir: &std::path::Path,
        model_activity: Arc<DecoderActivity>,
    ) -> Result<Self, String> {
        let tray = Tray::new(&repaint).map_err(|error| error.to_string())?;
        let (errors_tx, errors) = mpsc::channel();
        let (palette_tx, palette_rx) = mpsc::channel();
        let hotkey = HotkeyListener::register(repaint.clone());
        let (hotkey, hotkey_error) = match hotkey {
            Ok(listener) => {
                let warning = listener.warning.clone();
                (Some(listener), warning)
            }
            Err(problem) => (None, Some(problem)),
        };
        let input = InputWriter::spawn(repaint.clone())?;
        let updater = WindowsUpdater::new(program_dir, repaint.clone());
        let downloads = ModelDownloads::new(repaint.clone());
        Ok(Self {
            view,
            client,
            capture: None,
            generation: Arc::new(AtomicU64::new(0)),
            errors,
            errors_tx,
            repaint,
            window: WindowLifecycle {
                had_focus: true,
                ..WindowLifecycle::default()
            },
            microphone_name: MicStream::default_device_name()
                .unwrap_or_else(|problem| format!("Unavailable ({problem})")),
            monitor: Arc::new(CaptureMonitor::default()),
            preview_input: false,
            capture_feed_asr: false,
            microphone_error: None,
            voice_metrics: VoiceTelemetry::default(),
            model_activity,
            model_dir,
            import_notice: None,
            microphones: MicStream::device_names().unwrap_or_default(),
            hotkey,
            hotkey_error,
            input,
            editor: EditorAttachment::default(),
            retry_after: None,
            last_sent_text: None,
            last_delivered_text: None,
            languages: LanguageEditor::default(),
            starting: StartTransition::default(),
            session_transition: SessionTransition::default(),
            palette_tx,
            palette_rx,
            waveform: VecDeque::from(vec![0.0; 40]),
            tray,
            close_signal,
            updater,
            downloads,
        })
    }

    fn process_tray(&mut self, ctx: &egui::Context) {
        let actions = self.tray.pending();
        for action in actions {
            match action {
                TrayAction::Open => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::Exit => {
                    self.preview_input = false;
                    self.window.exit_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn check_maintenance_shutdown(&mut self, ctx: &egui::Context) {
        if std::fs::read_to_string(&self.close_signal)
            .is_ok_and(|value| value == "IrisLive.Close.v1")
        {
            self.window.exit_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn keep_resident(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.viewport().close_requested()) && !self.window.exit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            // Hiding the UI cannot leave an Activity-owned microphone running.
            self.preview_input = false;
            let _ = self.client.send(Intent::Backgrounded(Owner::ActivityLive));
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        self.process_tray(ctx);
        self.check_maintenance_shutdown(ctx);
        self.keep_resident(ctx);
        if self.window.exit_requested {
            return;
        }
        self.poll_hotkey();
        self.poll_editor();
        self.process_palette_actions();
        self.update_capture();
        self.updater.poll();
        self.downloads.poll(&self.client);
        self.sync_editor();
        self.reconcile_voice_session();
        self.update_waveform();
        // Viewports must be created during App::ui, never during App::logic.
        // Installer requests are stored in the protected installation
        // directory, including while the main window is hidden in the tray.
        ctx.request_repaint_after(std::time::Duration::from_millis(
            if self.window.voice_palette {
                33
            } else if self.capture.is_some() {
                80
            } else {
                250
            },
        ));
        if self.window.voice_palette {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn show_palette(&mut self, ctx: &egui::Context) {
        if let (true, Some(snapshot)) = (self.window.voice_palette, self.client.snapshot()) {
            let metrics = self.voice_metrics.sample(
                snapshot.transcript.committed(),
                self.monitor.dropped.load(Ordering::Relaxed),
            );
            let display = dictation_panel::OverlayInfo {
                metrics,
                warning: self.hotkey_error.as_deref(),
                model: dictation_panel::ModelStatus {
                    busy: self.model_activity.busy(),
                    last_ms: self.model_activity.last_ms(),
                    finishing: self.session_transition.pending_stop
                        || self.starting.stop_after_start,
                    editing: self.languages.language_editor_open,
                },
            };
            dictation_panel::show(
                ctx,
                &snapshot,
                self.waveform.make_contiguous(),
                display,
                &self.palette_tx,
            );
        }
    }

    fn update_waveform(&mut self) {
        if !self.window.voice_palette {
            return;
        }
        let active = self
            .client
            .snapshot()
            .is_some_and(|snapshot| snapshot.phase == Phase::Capturing(Owner::VoiceKeyboard));
        let level = if active {
            f32::from_bits(self.monitor.peak.load(Ordering::Acquire))
        } else {
            0.0
        };
        let _ = self.waveform.pop_front();
        self.waveform.push_back(level);
    }

    fn reconcile_voice_session(&mut self) {
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        self.voice_metrics.observe(snapshot.phase);
        if snapshot.phase == Phase::Paused(Owner::VoiceKeyboard) {
            self.session_transition.pause_pending = false;
            if self.languages.resume_after_language_edit
                && !self.languages.language_editor_open
                && !self.session_transition.pending_stop
            {
                self.languages.resume_after_language_edit = false;
                self.request_voice_resume();
            }
        }
        if self.starting.pending_start && snapshot.phase == Phase::Capturing(Owner::VoiceKeyboard) {
            self.starting.pending_start = false;
            if self.starting.stop_after_start {
                self.starting.stop_after_start = false;
                self.request_voice_finish();
            } else if self.editor.needs_retarget {
                let _ = self.client.send(Intent::Pause(Owner::VoiceKeyboard));
            }
        }
        if self.starting.pending_start
            && snapshot.phase == Phase::Idle
            && snapshot.last_error.is_some()
        {
            self.starting.pending_start = false;
            self.starting.stop_after_start = false;
            self.hotkey_error = snapshot.last_error;
            self.window.voice_palette = false;
            self.clear_editor();
        }
        if self.session_transition.pending_stop
            && snapshot.phase == Phase::Idle
            && (!self.editor.input_ready
                || self.last_delivered_text == Some(snapshot.transcript.revision()))
        {
            self.session_transition.pending_stop = false;
            self.session_transition.pause_pending = false;
            self.starting.stop_after_start = false;
            self.window.voice_palette = false;
            self.languages.language_editor_open = false;
            self.languages.resume_after_language_edit = false;
            self.clear_editor();
            self.hotkey_error = None;
        }
    }

    fn process_palette_actions(&mut self) {
        let commands: Vec<_> = self.palette_rx.try_iter().collect();
        for action in commands {
            self.handle_palette_action(action);
        }
    }

    fn handle_palette_action(&mut self, action: dictation_panel::Action) {
        match action {
            dictation_panel::Action::Pause => self.request_voice_pause(),
            dictation_panel::Action::Resume => self.request_voice_resume(),
            dictation_panel::Action::Stop => self.request_voice_finish(),
            dictation_panel::Action::EditLanguages => self.open_language_editor(),
            dictation_panel::Action::DoneLanguages => self.languages.language_editor_open = false,
            dictation_panel::Action::SetLanguages(selection) => {
                let _ = self.client.send(Intent::SetLanguages(selection));
            }
        }
    }

    fn open_language_editor(&mut self) {
        if self.session_transition.pending_stop || self.languages.language_editor_open {
            return;
        }
        self.languages.resume_after_language_edit = self
            .client
            .snapshot()
            .is_some_and(|snapshot| snapshot.phase == Phase::Capturing(Owner::VoiceKeyboard));
        self.languages.language_editor_open = true;
        if self.languages.resume_after_language_edit {
            self.request_voice_pause();
        }
    }

    /// The primary shortcut stops microphone delivery immediately, then lets
    /// the serialized ASR worker finalize and the editor apply the last words.
    /// The OSD must remain until both acknowledgements arrive.
    fn request_voice_finish(&mut self) {
        self.languages.language_editor_open = false;
        self.languages.resume_after_language_edit = false;
        if self.session_transition.pending_stop {
            return;
        }
        if self.editor.pending_capture {
            self.editor.pending_capture = false;
            self.input.release();
            self.window.voice_palette = false;
            return;
        }
        let phase = self.client.snapshot().map(|state| state.phase);
        match phase {
            Some(Phase::Capturing(Owner::VoiceKeyboard) | Phase::Paused(Owner::VoiceKeyboard)) => {
                self.capture = None;
                self.monitor.clear_levels();
                self.session_transition.pause_pending = false;
                self.session_transition.pending_stop = self
                    .client
                    .send(Intent::Finalize(Owner::VoiceKeyboard))
                    .is_ok();
            }
            Some(Phase::Idle) if self.starting.pending_start => {
                self.starting.stop_after_start = true;
            }
            Some(Phase::Idle) => {
                self.window.voice_palette = false;
                self.clear_editor();
            }
            _ => {}
        }
    }

    fn request_voice_pause(&mut self) {
        if self.session_transition.pending_stop || self.session_transition.pause_pending {
            return;
        }
        if self
            .client
            .snapshot()
            .is_some_and(|s| s.phase == Phase::Capturing(Owner::VoiceKeyboard))
        {
            self.capture = None;
            self.monitor.clear_levels();
            self.session_transition.pause_pending = self
                .client
                .send(Intent::Pause(Owner::VoiceKeyboard))
                .is_ok();
        }
    }

    fn request_voice_resume(&mut self) {
        if self.session_transition.pending_stop
            || self.session_transition.pause_pending
            || self.languages.language_editor_open
        {
            return;
        }
        if self
            .client
            .snapshot()
            .is_some_and(|s| s.phase == Phase::Paused(Owner::VoiceKeyboard))
        {
            if self.editor.needs_retarget {
                self.retry_capture();
            } else {
                let _ = self.client.send(Intent::Resume(Owner::VoiceKeyboard));
            }
        }
    }

    fn update_capture(&mut self) {
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        self.generation
            .store(snapshot.transcript.generation(), Ordering::Release);
        let recognition = self.recognition_capture_active(snapshot.phase);
        let settings_visible = self.view.screen() == Screen::Settings;
        if snapshot.phase != Phase::Idle || !settings_visible {
            self.preview_input = false;
        }
        let preview = self.preview_input && settings_visible && snapshot.phase == Phase::Idle;
        let active = recognition || preview;
        if self.capture.is_some() && (!active || self.capture_feed_asr != recognition) {
            self.capture = None;
            self.capture_feed_asr = false;
            self.monitor.clear_levels();
        }
        if active && self.capture.is_none() {
            self.start_capture(recognition);
        }
        self.process_capture_errors();
    }

    const fn recognition_capture_active(&self, phase: Phase) -> bool {
        !self.session_transition.pending_stop
            && !self.session_transition.pause_pending
            && !self.starting.stop_after_start
            && matches!(
                phase,
                Phase::Capturing(Owner::ActivityLive | Owner::VoiceKeyboard)
            )
    }

    fn process_capture_errors(&mut self) {
        while let Ok(error) = self.errors.try_recv() {
            let recognition = self.capture_feed_asr;
            self.capture = None;
            self.capture_feed_asr = false;
            self.monitor.clear_levels();
            if recognition {
                let _ = self.client.send(Intent::CaptureFailed(error));
            } else {
                self.preview_input = false;
                self.microphone_error = Some(error);
            }
        }
    }

    fn start_capture(&mut self, feed_asr: bool) {
        let context = self.repaint.clone();
        let wake = Arc::new(move || context.request_repaint());
        let selected = self
            .client
            .snapshot()
            .and_then(|state| state.settings.microphone_device);
        self.monitor.reset();
        match MicStream::open(
            self.client.clone(),
            self.generation.clone(),
            self.errors_tx.clone(),
            wake,
            self.monitor.clone(),
            selected.as_deref(),
            feed_asr,
        ) {
            Ok(mic) => {
                self.capture = Some(mic);
                self.capture_feed_asr = feed_asr;
                self.microphone_error = None;
            }
            Err(problem) => {
                self.capture_feed_asr = false;
                if feed_asr {
                    let _ = self.client.send(Intent::CaptureFailed(problem));
                } else {
                    self.preview_input = false;
                    self.microphone_error = Some(problem);
                }
            }
        }
    }

    fn poll_hotkey(&mut self) {
        let events: Vec<HotkeyAction> = self
            .hotkey
            .as_ref()
            .map(|listener| listener.events.try_iter().collect())
            .unwrap_or_default();
        for action in events {
            if self.session_transition.pending_stop {
                continue;
            }
            let Some(snapshot) = self.client.snapshot() else {
                continue;
            };
            match (action, snapshot.phase) {
                (HotkeyAction::ToggleRecording, _) if self.starting.pending_start => {
                    self.capture = None;
                    self.monitor.clear_levels();
                    self.starting.stop_after_start = true;
                }
                (HotkeyAction::ToggleRecording, _) if self.editor.pending_capture => {
                    self.request_voice_finish();
                }
                (HotkeyAction::ToggleRecording, Phase::Idle)
                    if snapshot.selected_model.is_some() =>
                {
                    self.retry_capture();
                }
                (
                    HotkeyAction::ToggleRecording,
                    Phase::Capturing(Owner::VoiceKeyboard) | Phase::Paused(Owner::VoiceKeyboard),
                ) => self.request_voice_finish(),
                (HotkeyAction::PauseResume, Phase::Capturing(Owner::VoiceKeyboard)) => {
                    self.request_voice_pause();
                }
                (HotkeyAction::PauseResume, Phase::Paused(Owner::VoiceKeyboard)) => {
                    self.request_voice_resume();
                }
                _ => {}
            }
        }
    }

    fn poll_editor(&mut self) {
        let events: Vec<_> = self.input.events.try_iter().collect();
        for event in events {
            match event {
                EditorEvent::Acquired if self.editor.pending_capture => {
                    self.start_external_session();
                }
                EditorEvent::Acquired => self.input.release(),
                EditorEvent::Ignored => self.editor.pending_capture = false,
                EditorEvent::Delivered { revision, latency } => {
                    self.last_delivered_text = Some(revision);
                    self.retry_after = None;
                    self.voice_metrics.delivered(latency);
                }
                EditorEvent::Retry(problem) => {
                    self.hotkey_error = Some(problem);
                    // A verification failure before injection can be retried
                    // with the latest snapshot; never replay an unknown send.
                    self.voice_metrics.warning();
                    self.last_sent_text = None;
                    self.retry_after = Some(Instant::now() + Duration::from_millis(120));
                }
                EditorEvent::Failed(problem) => self.pause_for_editor_error(problem),
            }
        }
    }

    fn retry_capture(&mut self) {
        if self.editor.pending_capture
            || self.starting.pending_start
            || self.session_transition.pending_stop
        {
            return;
        }
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        let request = EditorCommand::Acquire {
            committed: snapshot.transcript.committed().to_owned(),
            generation: snapshot.transcript.generation(),
        };
        match self.input.offer(request) {
            Ok(true) => self.editor.pending_capture = true,
            Ok(false) => {}
            Err(problem) => self.hotkey_error = Some(problem),
        }
    }

    fn start_external_session(&mut self) {
        self.editor.pending_capture = false;
        let Some(snapshot) = self.client.snapshot() else {
            self.clear_editor();
            return;
        };
        let resuming =
            self.editor.needs_retarget && snapshot.phase == Phase::Paused(Owner::VoiceKeyboard);
        if !resuming && snapshot.phase != Phase::Idle {
            self.clear_editor();
            return;
        }
        let intent = if resuming {
            Intent::Resume(Owner::VoiceKeyboard)
        } else {
            Intent::Start(Owner::VoiceKeyboard)
        };
        match self.client.send(intent) {
            Ok(_) => {
                if !resuming {
                    self.voice_metrics.begin(snapshot.transcript.committed());
                    self.monitor.reset();
                }
                self.editor.input_ready = true;
                self.editor.needs_retarget = false;
                self.last_sent_text = None;
                self.last_delivered_text = None;
                self.retry_after = None;
                self.hotkey_error = None;
                self.window.voice_palette = true;
                self.starting.pending_start = !resuming;
            }
            Err(problem) => {
                self.hotkey_error = Some(format!("Cannot start dictation: {problem:?}"));
                self.clear_editor();
            }
        }
    }

    fn sync_editor(&mut self) {
        if !self.editor.input_ready || self.retry_after.is_some_and(|until| Instant::now() < until)
        {
            return;
        }
        let Some(snapshot) = self.client.snapshot() else {
            return;
        };
        let revision = snapshot.transcript.revision();
        if self.last_sent_text == Some(revision) {
            return;
        }
        let request = EditorCommand::Update {
            committed: snapshot.transcript.committed().to_owned(),
            partial: snapshot.transcript.partial().to_owned(),
            generation: snapshot.transcript.generation(),
            revision,
            queued_at: Instant::now(),
        };
        match self.input.offer(request) {
            Ok(true) => self.last_sent_text = Some(revision),
            Ok(false) => {}
            Err(problem) => self.pause_for_editor_error(problem),
        }
    }

    fn clear_editor(&mut self) {
        self.languages.language_editor_open = false;
        self.languages.resume_after_language_edit = false;
        self.editor.input_ready = false;
        self.editor.pending_capture = false;
        self.editor.needs_retarget = false;
        self.last_sent_text = None;
        self.last_delivered_text = None;
        self.retry_after = None;
        self.voice_metrics.reset();
        self.input.release();
    }

    fn pause_for_editor_error(&mut self, problem: String) {
        self.hotkey_error = Some(problem);
        if self.session_transition.pending_stop {
            self.editor.input_ready = false;
            self.input.release();
            return;
        }
        self.voice_metrics.warning();
        self.editor.input_ready = false;
        self.editor.needs_retarget = true;
        self.retry_after = None;
        self.input.release();
        match self.client.snapshot().map(|state| state.phase) {
            Some(Phase::Capturing(Owner::VoiceKeyboard)) => {
                let _ = self.client.send(Intent::Pause(Owner::VoiceKeyboard));
            }
            Some(Phase::Paused(Owner::VoiceKeyboard)) => {}
            Some(Phase::Idle) if self.starting.pending_start => {}
            _ => {
                self.window.voice_palette = false;
                self.clear_editor();
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent clear is necessary for the separate translucent OSD
        // viewport. The root window explicitly paints its opaque surface.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Keep the main window opaque independently of the translucent OSD.
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
        let focused = ui.input(|input| input.focused);
        if self.window.had_focus
            && !focused
            && self
                .client
                .snapshot()
                .is_some_and(|snapshot| snapshot.phase == Phase::Capturing(Owner::ActivityLive))
        {
            let _ = self.client.send(Intent::Backgrounded(Owner::ActivityLive));
        }
        self.window.had_focus = focused;

        let compact = ui.available_width() < 650.0;
        let locale = self.view.locale();
        window_chrome::caption(ui, locale, |caption| {
            if compact {
                self.view.compact_navigation(caption);
            }
        });

        let mut chrome = DesktopChrome {
            client: &self.client,
            model_dir: &self.model_dir,
            import_notice: &mut self.import_notice,
            microphones: &mut self.microphones,
            microphone_name: &self.microphone_name,
            monitor: &self.monitor,
            source: self.capture.as_ref().map(MicStream::source),
            capturing: self.capture_feed_asr,
            preview_input: &mut self.preview_input,
            previewing: self.capture.is_some() && !self.capture_feed_asr,
            microphone_error: &mut self.microphone_error,
            updater: &mut self.updater,
            downloads: &mut self.downloads,
        };
        self.view
            .ui_with_caption(ui, &mut |slot, content| chrome.render(slot, content));
        window_chrome::resize_edges(ui);
        // Render deferred OSD only in an egui UI pass. The hidden root is
        // explicitly painted while dictating, so the child viewport survives.
        self.show_palette(ui.ctx());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.capture = None;
        self.capture_feed_asr = false;
        self.preview_input = false;
        self.monitor.clear_levels();
        self.view.close();
    }
}

#[cfg(test)]
mod tests {
    use super::data_subdir;

    #[test]
    fn stable_and_nightly_have_separate_settings_folders() {
        assert_eq!(data_subdir(None), "Iris Live");
        assert_eq!(data_subdir(Some("stable")), "Iris Live");
        assert_eq!(data_subdir(Some("nightly")), "Iris Live Nightly");
    }
}
