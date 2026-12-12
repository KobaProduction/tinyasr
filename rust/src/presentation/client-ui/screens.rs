//! Iris Live's own screens. No VPN domain or platform-specific code.
use crate::{theme, widgets};
use egui::{Color32, Ui};
use iris_live_stt_application::{Intent, Snapshot};
use iris_live_stt_domain::{
    Phase,
    language::{LanguageSelection, LanguageTag},
    settings::{Appearance, Locale},
};
use iris_live_stt_presentation::{Key, primary_action, text};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlatformSlot {
    ModelImport,
    Microphone,
    Updates,
}

pub fn home(
    ui: &mut Ui,
    snapshot: &Snapshot,
    show_transcript: bool,
    submit: &mut dyn FnMut(Intent),
) {
    let locale = snapshot.settings.locale;
    widgets::section(ui, text(locale, Key::Live), |ui| {
        widgets::labeled_row(ui, text(locale, Key::Model), |ui| {
            ui.add(
                egui::Label::new(
                    snapshot
                        .selected_model
                        .as_deref()
                        .unwrap_or_else(|| text(locale, Key::MissingModel)),
                )
                .truncate(),
            );
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let (action, intent) = primary_action(snapshot);
            if ui
                .add_enabled(
                    action.enabled,
                    egui::Button::new(text(locale, action.label)),
                )
                .clicked()
                && let Some(intent) = intent
            {
                submit(intent);
            }
            let owner = match snapshot.phase {
                Phase::Capturing(owner) | Phase::Paused(owner) => Some(owner),
                Phase::Idle | Phase::Releasing(_) => None,
            };
            if ui
                .add_enabled(owner.is_some(), egui::Button::new(text(locale, Key::Stop)))
                .clicked()
                && let Some(owner) = owner
            {
                submit(Intent::Stop(owner));
            }
        });
    });
    if !show_transcript {
        ui.weak(if locale == Locale::Russian {
            "Внешняя диктовка: текст направляется прямо в выбранное поле."
        } else {
            "External dictation: words go directly into the selected field."
        });
        return;
    }
    widgets::section(ui, text(locale, Key::Transcript), |ui| {
        let transcript = &snapshot.transcript;
        if transcript.is_empty() {
            ui.weak(text(locale, Key::EmptyTranscript));
            ui.add_space(60.0);
        } else {
            ui.label(transcript.committed());
        }
        if !transcript.partial().is_empty() {
            ui.label(
                egui::RichText::new(transcript.partial())
                    .color(theme::signal())
                    .italics(),
            );
        }
        if ui
            .add_enabled(
                !transcript.is_empty(),
                egui::Button::new(text(locale, Key::Clear)),
            )
            .clicked()
        {
            submit(Intent::ClearTranscript);
        }
    });
}

pub fn models(
    ui: &mut Ui,
    snapshot: &Snapshot,
    submit: &mut dyn FnMut(Intent),
    platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
) {
    let locale = snapshot.settings.locale;
    widgets::section(ui, text(locale, Key::InstalledModels), |ui| {
        if snapshot.models.is_empty() {
            ui.label(text(locale, Key::EmptyModels));
        }
        for model in &snapshot.models {
            let selected = snapshot.selected_model.as_deref() == Some(model.id.as_str());
            let button = egui::Button::selectable(selected, &model.label)
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 32.0));
            if ui.add(button).clicked() {
                submit(Intent::SelectModel(model.id.clone()));
            }
        }
        ui.horizontal(|row| {
            if row
                .add(
                    egui::Button::new(if locale == Locale::Russian {
                        "Обновить список"
                    } else {
                        "Refresh models"
                    })
                    .truncate(),
                )
                .clicked()
            {
                submit(Intent::RefreshModels);
            }
        });
        ui.separator();
        platform(PlatformSlot::ModelImport, ui);
    });
    widgets::section(ui, text(locale, Key::Languages), |ui| {
        ui.weak(text(locale, Key::ModelLanguagesHint));
        let selection = &snapshot.settings.language_selection;
        let idle = snapshot.phase == Phase::Idle;
        let model = selected_model(snapshot);
        let Some(model) = model else {
            ui.weak(text(locale, Key::MissingModel));
            return;
        };
        ui.add(egui::Label::new(egui::RichText::new(&model.label).strong()).truncate());
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .radio(selection.is_automatic(), text(locale, Key::Auto))
                    .clicked()
                {
                    submit(Intent::SetLanguages(LanguageSelection::Automatic));
                }
                if ui
                    .radio(!selection.is_automatic(), text(locale, Key::Manual))
                    .clicked()
                    && let Some(first) = preferred_language(&model.languages, locale)
                {
                    submit(Intent::SetLanguages(LanguageSelection::Manual(vec![
                        first.clone(),
                    ])));
                }
            });
            if !selection.is_automatic() {
                manual_languages(ui, model.languages.as_slice(), selection, locale, submit);
            }
        });
    });
}

fn selected_model(snapshot: &Snapshot) -> Option<&iris_live_stt_application::ModelDescriptor> {
    snapshot
        .models
        .iter()
        .find(|model| snapshot.selected_model.as_ref() == Some(&model.id))
}

fn preferred_language(available: &[LanguageTag], locale: Locale) -> Option<&LanguageTag> {
    let preferred = if locale == Locale::Russian {
        "ru"
    } else {
        "en"
    };
    available
        .iter()
        .find(|tag| tag.as_str() == preferred)
        .or_else(|| available.first())
}

fn language_name(tag: &LanguageTag, locale: Locale) -> &str {
    match tag.as_str() {
        "ru" => text(locale, Key::Russian),
        "en" => text(locale, Key::English),
        "uk" => text(locale, Key::Ukrainian),
        _ => tag.as_str(),
    }
}

fn manual_languages(
    ui: &mut Ui,
    available: &[LanguageTag],
    selection: &LanguageSelection,
    locale: Locale,
    submit: &mut dyn FnMut(Intent),
) {
    ui.horizontal_wrapped(|ui| {
        for tag in available {
            let enabled = selection.selected().contains(tag);
            let mut chosen = enabled;
            if ui
                .checkbox(&mut chosen, language_name(tag, locale))
                .changed()
            {
                let mut selected = selection.selected().to_vec();
                if enabled {
                    selected.retain(|candidate| candidate != tag);
                } else {
                    selected.push(tag.clone());
                }
                if !selected.is_empty() {
                    submit(Intent::SetLanguages(LanguageSelection::Manual(selected)));
                }
            }
        }
    });
}

pub fn settings(
    ui: &mut Ui,
    snapshot: &Snapshot,
    submit: &mut dyn FnMut(Intent),
    platform: &mut dyn FnMut(PlatformSlot, &mut Ui),
) {
    let locale = snapshot.settings.locale;
    widgets::section(ui, text(locale, Key::AudioInput), |ui| {
        platform(PlatformSlot::Microphone, ui);
        let mut meter = snapshot.settings.microphone_meter;
        if ui
            .checkbox(
                &mut meter,
                if locale == Locale::Russian {
                    "Показывать диагностику Peak/RMS"
                } else {
                    "Show Peak/RMS diagnostics"
                },
            )
            .on_hover_text(if locale == Locale::Russian {
                "Peak — максимальная амплитуда, RMS — среднеквадратичный уровень. Для проверки без диктовки используйте кнопку «Проверить уровни микрофона» выше."
            } else {
                "Peak is the maximum amplitude; RMS is the root-mean-square level. Use Preview input levels above to test without dictation."
            })
            .changed()
        {
            submit(Intent::ShowMicLevel(meter));
        }
    });
    widgets::section(ui, text(locale, Key::Interface), |ui| {
        interface_settings(ui, snapshot, submit);
    });
}

fn interface_settings(ui: &mut Ui, snapshot: &Snapshot, submit: &mut dyn FnMut(Intent)) {
    let locale = snapshot.settings.locale;
    widgets::labeled_row(ui, text(locale, Key::InterfaceLanguage), |ui| {
        for (value, label) in [
            (Locale::Russian, Key::Russian),
            (Locale::English, Key::English),
        ] {
            if ui
                .add(egui::Button::selectable(
                    locale == value,
                    text(locale, label),
                ))
                .clicked()
            {
                submit(Intent::SetLocale(value));
            }
        }
    });
    ui.add_space(12.0);
    widgets::labeled_row(ui, text(locale, Key::Appearance), |ui| {
        for (value, label) in [
            (Appearance::System, Key::System),
            (Appearance::Dark, Key::Dark),
            (Appearance::Light, Key::Light),
        ] {
            if ui
                .add(egui::Button::selectable(
                    snapshot.settings.appearance == value,
                    text(locale, label),
                ))
                .clicked()
            {
                submit(Intent::SetAppearance(value));
            }
        }
    });
}

pub fn about(ui: &mut Ui, snapshot: &Snapshot, platform: &mut dyn FnMut(PlatformSlot, &mut Ui)) {
    let locale = snapshot.settings.locale;
    widgets::section(ui, "Iris Live", |ui| {
        widgets::labeled_row(ui, text(locale, Key::DevelopedBy), |ui| {
            ui.label("Koba Production");
        });
        widgets::labeled_row(ui, text(locale, Key::Platforms), |ui| {
            ui.label("Windows · Android");
        });
        ui.separator();
        ui.weak(text(locale, Key::SharedCore));
        ui.weak(text(locale, Key::Offline));
        ui.colored_label(Color32::GRAY, text(locale, Key::MicrophoneCapture));
    });
    widgets::section(ui, text(locale, Key::Updates), |ui| {
        platform(PlatformSlot::Updates, ui);
    });
}
