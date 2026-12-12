//! UI reads one borrowed snapshot and emits typed application commands.
use crate::{
    layout::Viewport,
    screens::{self, PlatformSlot},
    theme, widgets,
};
use egui::{Context, Ui};
use iris_live_stt_application::{Intent, Snapshot};
use iris_live_stt_domain::{Owner, Phase, settings::Locale};
use iris_live_stt_presentation::{Controller, Key, Screen, text};

pub struct SpeechView {
    controller: Controller,
    screen: Screen,
    viewport: Viewport,
    appearance: iris_live_stt_domain::settings::Appearance,
    external_dictation: bool,
}

impl SpeechView {
    #[must_use]
    pub fn new(context: &Context, controller: Controller) -> Self {
        theme::apply(context, controller.snapshot().settings.appearance);
        let appearance = controller.snapshot().settings.appearance;
        Self {
            controller,
            screen: Screen::Home,
            viewport: Viewport::Mobile,
            appearance,
            external_dictation: false,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.ui_with(ui, &mut |slot, ui| {
            if slot == PlatformSlot::Updates {
                ui.weak("Обновление доступно через установленное приложение Windows или Android.");
            }
        });
    }

    pub fn ui_with(&mut self, ui: &mut Ui, platform: &mut dyn FnMut(PlatformSlot, &mut Ui)) {
        self.ui_with_mode(ui, platform, false);
    }

    /// The Windows titlebar already owns the compact navigation control.
    pub fn ui_with_caption(
        &mut self,
        ui: &mut Ui,
        platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
    ) {
        self.ui_with_mode(ui, platform, true);
    }

    fn ui_with_mode(
        &mut self,
        ui: &mut Ui,
        platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
        has_caption_navigation: bool,
    ) {
        self.controller.refresh();
        let snapshot = self.controller.snapshot().clone();
        match snapshot.phase {
            Phase::Capturing(Owner::VoiceKeyboard) | Phase::Paused(Owner::VoiceKeyboard) => {
                self.external_dictation = true;
            }
            Phase::Capturing(Owner::ActivityLive) => self.external_dictation = false,
            _ => {}
        }
        if self.appearance != snapshot.settings.appearance {
            theme::apply(ui.ctx(), snapshot.settings.appearance);
            self.appearance = snapshot.settings.appearance;
        }
        self.viewport = Viewport::from_width(ui.available_width());
        if ui.available_width() < 650.0 {
            self.mobile(ui, &snapshot, platform, has_caption_navigation);
        } else {
            self.wide(ui, &snapshot, platform);
        }
    }

    fn mobile(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
        has_caption_navigation: bool,
    ) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                Self::title(ui, snapshot, self.screen);
                if !has_caption_navigation {
                    self.compact_navigation(ui);
                    ui.add_space(8.0);
                }
                self.viewport
                    .vertical_scroll(ui, "iris-mobile-scroll", |content| {
                        self.content(content, snapshot, platform);
                    });
            });
    }

    fn wide(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
    ) {
        egui::Panel::left("iris-navigation")
            .exact_size(166.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .inner_margin(10.0),
            )
            .show(ui, |nav| self.navigation(nav, snapshot));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(20, 16)),
            )
            .show(ui, |page| {
                Self::title(page, snapshot, self.screen);
                self.viewport
                    .vertical_scroll(page, "iris-main-scroll", |content| {
                        self.content(content, snapshot, platform);
                    });
            });
    }

    fn title(ui: &mut Ui, snapshot: &Snapshot, screen: Screen) -> egui::Response {
        let title = text(
            snapshot.settings.locale,
            match screen {
                Screen::Home => Key::Home,
                Screen::Models => Key::Models,
                Screen::Settings => Key::Settings,
                Screen::About => Key::About,
            },
        );
        let response = widgets::page_header(ui, title, |_| {});
        if screen == Screen::Home {
            ui.weak(text(snapshot.settings.locale, Key::Offline));
            ui.add_space(13.0);
        }
        response
    }

    /// Koba PC Manager's compact header menu, also used without titlebar on Android.
    pub fn compact_navigation(&mut self, ui: &mut Ui) {
        let locale = self.controller.snapshot().settings.locale;
        let key = self.current_key();
        egui::ComboBox::from_id_salt("iris-compact-navigation")
            .width(ui.available_width().clamp(1.0, 148.0))
            .selected_text(text(locale, key))
            .truncate()
            .show_ui(ui, |choices| {
                for (page, key) in Self::pages() {
                    choices.selectable_value(&mut self.screen, page, text(locale, key));
                }
            });
    }

    fn navigation(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        ui.add_space(4.0);
        for (page, key) in Self::pages() {
            let button =
                egui::Button::selectable(self.screen == page, text(snapshot.settings.locale, key))
                    .truncate()
                    .min_size(egui::vec2(ui.available_width(), 31.0));
            if ui.add(button).clicked() {
                self.screen = page;
            }
        }
    }

    const fn current_key(&self) -> Key {
        match self.screen {
            Screen::Home => Key::Home,
            Screen::Models => Key::Models,
            Screen::Settings => Key::Settings,
            Screen::About => Key::About,
        }
    }

    const fn pages() -> [(Screen, Key); 4] {
        [
            (Screen::Home, Key::Home),
            (Screen::Models, Key::Models),
            (Screen::Settings, Key::Settings),
            (Screen::About, Key::About),
        ]
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
    ) {
        let mut submit = |intent: Intent| {
            self.controller.submit(intent);
        };
        match self.screen {
            Screen::Home => screens::home(ui, snapshot, !self.external_dictation, &mut submit),
            Screen::Models => screens::models(ui, snapshot, &mut submit, platform),
            Screen::Settings => screens::settings(ui, snapshot, &mut submit, platform),
            Screen::About => screens::about(ui, snapshot, platform),
        }
        if let Some(error) = &snapshot.last_error {
            ui.add_space(8.0);
            ui.colored_label(egui::Color32::from_rgb(230, 94, 98), error);
            if ui
                .button(text(snapshot.settings.locale, Key::Clear))
                .clicked()
            {
                self.controller.submit(Intent::DismissError);
            }
        }
    }

    pub fn close(&mut self) {
        self.controller.close();
    }
    #[must_use]
    pub const fn screen(&self) -> Screen {
        self.screen
    }
    pub const fn set_screen(&mut self, screen: Screen) {
        self.screen = screen;
    }
    #[must_use]
    pub const fn locale(&self) -> Locale {
        self.controller.snapshot().settings.locale
    }
}

#[cfg(test)]
mod tests {
    use super::SpeechView;
    use egui::{Context, RawInput, Rect, pos2};
    use iris_live_stt_application::{
        ClientSession, Intent, Notifier, RequestId, Snapshot, SubmitError,
    };
    use iris_live_stt_domain::{
        Phase,
        settings::{Locale, Settings},
        transcript::Transcript,
    };
    use iris_live_stt_presentation::{Controller, Screen};
    use std::sync::Arc;

    struct SnapshotOnly(Snapshot);

    impl ClientSession for SnapshotOnly {
        fn snapshot(&self) -> Option<Snapshot> {
            Some(self.0.clone())
        }
        fn send(&self, _: Intent) -> Result<RequestId, SubmitError> {
            Ok(RequestId(1))
        }
        fn subscribe(&self, _: Notifier) -> Result<u64, SubmitError> {
            Ok(1)
        }
        fn unsubscribe(&self, _: u64) {}
        fn shutdown(&self) {}
    }

    #[test]
    fn title_stays_on_one_line_even_when_viewport_is_130_points_wide() {
        for locale in [Locale::Russian, Locale::English] {
            let settings = Settings {
                locale,
                ..Settings::default()
            };
            let snapshot = Snapshot {
                revision: 1,
                phase: Phase::Idle,
                selected_model: None,
                models: Vec::new(),
                transcript: Transcript::default(),
                settings,
                last_error: None,
            };
            for width in [130.0, 170.0, 240.0, 320.0, 390.0, 440.0] {
                let context = Context::default();
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        egui::vec2(width, 270.0),
                    )),
                    ..RawInput::default()
                };
                let mut header = Rect::NOTHING;
                let mut output = context.run_ui(raw, |ui| {
                    header = SpeechView::title(ui, &snapshot, Screen::Home).rect;
                });
                assert!(
                    header.width() <= width + 1.0,
                    "Header exceeded {width} points: {header:?}"
                );
                assert!(
                    header.height() < 42.0,
                    "Header wrapped at {width} points: {header:?}"
                );
                output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn long_model_names_do_not_expand_compact_caption_layout() -> Result<(), SubmitError> {
        let snapshot = Snapshot {
            revision: 1,
            phase: Phase::Idle,
            selected_model: Some("en-ru-uk".into()),
            models: vec![iris_live_stt_application::ModelDescriptor {
                id: "en-ru-uk".into(),
                label: "EN RU UK – very long human-readable model name".repeat(5),
                languages: Vec::new(),
            }],
            transcript: Transcript::default(),
            settings: Settings {
                locale: Locale::Russian,
                ..Settings::default()
            },
            last_error: None,
        };
        let context = Context::default();
        let controller = Controller::new(Box::new(SnapshotOnly(snapshot)), Arc::new(|| {}))?;
        let mut view = SpeechView::new(&context, controller);
        view.screen = Screen::Models;
        for width in [130.0, 240.0, 440.0, 640.0, 850.0, 1100.0] {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    pos2(0.0, 0.0),
                    egui::vec2(width, 420.0),
                )),
                ..RawInput::default()
            };
            let mut used_width = 0.0;
            let mut output = context.run_ui(raw, |ui| {
                view.ui_with_caption(ui, &mut |_, _| {});
                used_width = ui.min_rect().width();
            });
            assert!(
                used_width <= width + 1.0,
                "Long model name expanded {width} to {used_width}"
            );
            output.textures_delta.clear();
        }
        Ok(())
    }

    #[test]
    fn program_updates_are_only_on_the_about_page() -> Result<(), SubmitError> {
        use crate::screens::PlatformSlot;
        let snapshot = Snapshot {
            revision: 1,
            phase: Phase::Idle,
            selected_model: None,
            models: Vec::new(),
            transcript: Transcript::default(),
            settings: Settings::default(),
            last_error: None,
        };
        let context = Context::default();
        let controller = Controller::new(Box::new(SnapshotOnly(snapshot)), Arc::new(|| {}))?;
        let mut view = SpeechView::new(&context, controller);
        for (page, expected) in [
            (Screen::Settings, PlatformSlot::Microphone),
            (Screen::About, PlatformSlot::Updates),
        ] {
            view.screen = page;
            let mut observed = Vec::new();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    pos2(0.0, 0.0),
                    egui::vec2(850.0, 670.0),
                )),
                ..RawInput::default()
            };
            let mut output = context.run_ui(input, |ui| {
                view.ui_with_caption(ui, &mut |slot, _| observed.push(slot));
            });
            assert_eq!(observed, [expected]);
            output.textures_delta.clear();
        }
        Ok(())
    }

    #[test]
    fn egui_renders_mobile_tablet_and_windows_without_platform_services() -> Result<(), SubmitError>
    {
        let snapshot = Snapshot {
            revision: 1,
            phase: Phase::Idle,
            selected_model: None,
            models: Vec::new(),
            transcript: Transcript::default(),
            settings: Settings::default(),
            last_error: None,
        };
        let context = Context::default();
        let controller = Controller::new(Box::new(SnapshotOnly(snapshot)), Arc::new(|| {}))?;
        let mut view = SpeechView::new(&context, controller);
        for screen in [
            Screen::Home,
            Screen::Models,
            Screen::Settings,
            Screen::About,
        ] {
            view.screen = screen;
            for (width, height) in [
                (130.0, 180.0),
                (240.0, 280.0),
                (320.0, 480.0),
                (390.0, 780.0),
                (440.0, 480.0),
                (590.0, 630.0),
                (600.0, 700.0),
                (750.0, 1000.0),
                (1200.0, 780.0),
            ] {
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(width, height))),
                    ..RawInput::default()
                };
                let mut used_width = 0.0;
                let mut output = context.run_ui(raw, |ui| {
                    view.ui(ui);
                    used_width = ui.min_rect().width();
                });
                assert!(!output.shapes.is_empty(), "No shapes for width {width}");
                assert!(
                    used_width <= width + 1.0,
                    "{screen:?} expanded a {width}-point viewport to {used_width} points"
                );
                output.textures_delta.clear();
            }
        }
        Ok(())
    }
}
