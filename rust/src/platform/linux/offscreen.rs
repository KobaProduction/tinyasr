//! Deterministic software rendering of the actual shared egui paint meshes.
//! Works on headless Linux hosts without X11, Wayland, a GPU or a microphone.
use crate::{
    desktop::LinuxChrome,
    input::{Capture, InputSource, Meter},
};
use eframe::egui::{self, epaint};
use iris_live_stt_application::{
    PortError, SettingsPort, SpeechApplication, SpeechEvent, SpeechPort,
};
use iris_live_stt_client_core::ClientHandle;
use iris_live_stt_client_ui::SpeechView;
use iris_live_stt_domain::{
    language::{LanguageSelection, LanguageTag},
    settings::{Appearance, Settings},
};
use iris_live_stt_infrastructure::ModelDirectory;
use iris_live_stt_presentation::{Controller, Screen};
use num_traits::ToPrimitive;
use std::{collections::HashMap, path::Path, sync::Arc};

fn preview_client() -> Result<ClientHandle, Box<dyn std::error::Error>> {
    struct SilentSpeech;
    impl SpeechPort for SilentSpeech {
        fn models(&self) -> Result<Vec<iris_live_stt_application::ModelDescriptor>, PortError> {
            Ok(Vec::new())
        }
        fn languages(&self, _: &str) -> Result<Vec<LanguageTag>, PortError> {
            Ok(Vec::new())
        }
        fn start(&mut self, _: &str, _: &LanguageSelection) -> Result<(), PortError> {
            Ok(())
        }
        fn push(&mut self, _: &[f32]) -> Result<Vec<SpeechEvent>, PortError> {
            Ok(Vec::new())
        }
        fn finish(&mut self) -> Result<Vec<SpeechEvent>, PortError> {
            Ok(Vec::new())
        }
        fn clear_segment(&mut self) -> Result<(), PortError> {
            Ok(())
        }
    }
    struct MemorySettings;
    impl SettingsPort for MemorySettings {
        fn load(&self) -> Result<Settings, PortError> {
            Ok(Settings {
                appearance: Appearance::Dark,
                ..Settings::default()
            })
        }
        fn save(&mut self, _: &Settings) -> Result<(), PortError> {
            Ok(())
        }
    }
    let application = SpeechApplication::new(Box::new(SilentSpeech), Box::new(MemorySettings))
        .map_err(|error| error.detail)?;
    Ok(ClientHandle::spawn(application)?)
}

/// Capture the shared UI through egui's actual tessellator and software rasterization.
/// # Errors
/// Invalid dimensions, text renderer, PNG encoder, or file permissions.
pub fn capture(path: &Path, screen: Screen) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height) = (850_usize, 670_usize);
    let context = egui::Context::default();
    let client = preview_client()?;
    let controller = Controller::new(Box::new(client.clone()), Arc::new(|| {}))
        .map_err(|error| format!("preview controller: {error:?}"))?;
    let mut view = SpeechView::new(&context, controller);
    view.set_screen(screen);
    let models = ModelDirectory::new(std::env::temp_dir().join("iris-live-preview-models"));
    let mut source = InputSource::Pulse;
    let meter = Arc::new(Meter::default());
    let mut capture: Option<Capture> = None;
    let mut preview = false;
    let mut message = None;
    let mut model_path = String::new();
    let mut chrome = LinuxChrome {
        client: &client,
        models: &models,
        source: &mut source,
        meter: &meter,
        capture: &mut capture,
        preview: &mut preview,
        message: &mut message,
        model_path: &mut model_path,
    };
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(850.0, 670.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = context.run_ui(raw, |ui| {
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
        view.ui_with(ui, &mut |slot, content| chrome.slot(slot, content));
    });
    let meshes = context.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
    let textures_result = read_textures(&output.textures_delta);
    // Never let an error drop live egui texture deltas (double-panic on fail).
    output.textures_delta.clear();
    let textures = textures_result?;
    let mut pixels = vec![27_u8; width * height * 4];
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    for clipped in meshes {
        if let epaint::Primitive::Mesh(mesh) = clipped.primitive {
            let texture = textures.get(&mesh.texture_id);
            raster_mesh(
                &mut pixels,
                width,
                height,
                &clipped.clip_rect,
                &mesh,
                texture,
            );
        }
    }
    image::save_buffer(
        path,
        &pixels,
        u32::try_from(width)?,
        u32::try_from(height)?,
        image::ColorType::Rgba8,
    )?;
    Ok(())
}

fn read_textures(
    delta: &epaint::textures::TexturesDelta,
) -> Result<HashMap<egui::TextureId, egui::ColorImage>, String> {
    let mut result = HashMap::new();
    for (id, entries) in &delta.set {
        for entry in entries {
            let epaint::ImageData::Color(image) = &entry.image;
            if entry.pos.is_some() {
                return Err("Preview uses unexpectedly partial initial font texture".into());
            }
            result.insert(*id, image.as_ref().clone());
        }
    }
    Ok(result)
}

fn raster_mesh(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    clip: &egui::Rect,
    mesh: &epaint::Mesh,
    texture: Option<&egui::ColorImage>,
) {
    for indices in mesh.indices.chunks_exact(3) {
        let Some(a) = mesh
            .vertices
            .get(usize::try_from(indices[0]).unwrap_or_default())
        else {
            continue;
        };
        let Some(b) = mesh
            .vertices
            .get(usize::try_from(indices[1]).unwrap_or_default())
        else {
            continue;
        };
        let Some(c) = mesh
            .vertices
            .get(usize::try_from(indices[2]).unwrap_or_default())
        else {
            continue;
        };
        raster_triangle(pixels, width, height, clip, [a, b, c], texture);
    }
}

fn raster_triangle(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    clip: &egui::Rect,
    v: [&epaint::Vertex; 3],
    texture: Option<&egui::ColorImage>,
) {
    let x0 = v
        .iter()
        .map(|point| point.pos.x)
        .fold(f32::INFINITY, f32::min)
        .max(clip.min.x)
        .floor()
        .max(0.0)
        .to_usize()
        .unwrap_or_default();
    let x1 = v
        .iter()
        .map(|point| point.pos.x)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip.max.x)
        .ceil()
        .to_usize()
        .unwrap_or_default()
        .min(width);
    let y0 = v
        .iter()
        .map(|point| point.pos.y)
        .fold(f32::INFINITY, f32::min)
        .max(clip.min.y)
        .floor()
        .max(0.0)
        .to_usize()
        .unwrap_or_default();
    let y1 = v
        .iter()
        .map(|point| point.pos.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip.max.y)
        .ceil()
        .to_usize()
        .unwrap_or_default()
        .min(height);
    let area = edge(v[0].pos, v[1].pos, v[2].pos);
    if area.abs() < 0.00001 {
        return;
    }
    for y in y0..y1 {
        for x in x0..x1 {
            let at = egui::pos2(
                f32::from(u16::try_from(x).unwrap_or_default()) + 0.5,
                f32::from(u16::try_from(y).unwrap_or_default()) + 0.5,
            );
            let w = [
                edge(v[1].pos, v[2].pos, at) / area,
                edge(v[2].pos, v[0].pos, at) / area,
                edge(v[0].pos, v[1].pos, at) / area,
            ];
            if w.iter().all(|value| *value >= -0.00001) {
                let color = sample_color(v, w, texture);
                blend(&mut pixels[(y * width + x) * 4..][..4], color);
            }
        }
    }
}

fn edge(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (c.x - a.x).mul_add(b.y - a.y, -((c.y - a.y) * (b.x - a.x)))
}

fn sample_color(
    v: [&epaint::Vertex; 3],
    w: [f32; 3],
    texture: Option<&egui::ColorImage>,
) -> [f32; 4] {
    let uv = egui::pos2(
        w.iter()
            .enumerate()
            .map(|(i, weight)| weight * v[i].uv.x)
            .sum(),
        w.iter()
            .enumerate()
            .map(|(i, weight)| weight * v[i].uv.y)
            .sum(),
    );
    let tex = texture.map_or([255_u8; 4], |image| {
        let tx = (uv.x.clamp(0.0, 0.99999)
            * f32::from(u16::try_from(image.size[0]).unwrap_or_default()))
        .to_usize()
        .unwrap_or_default()
        .min(image.size[0] - 1);
        let ty = (uv.y.clamp(0.0, 0.99999)
            * f32::from(u16::try_from(image.size[1]).unwrap_or_default()))
        .to_usize()
        .unwrap_or_default()
        .min(image.size[1] - 1);
        image.pixels[ty * image.size[0] + tx].to_array()
    });
    let mut result = [0.0; 4];
    for (channel, out) in result.iter_mut().enumerate() {
        let component: f32 = w
            .iter()
            .enumerate()
            .map(|(i, weight)| weight * f32::from(v[i].color.to_array()[channel]))
            .sum();
        *out = component * f32::from(tex[channel]) / 255.0;
    }
    result
}

fn blend(target: &mut [u8], rgba: [f32; 4]) {
    let alpha = (rgba[3] / 255.0).clamp(0.0, 1.0);
    for channel in 0..3 {
        // egui provides premultiplied vertex and texture channels.
        let value = f32::from(target[channel]).mul_add(1.0 - alpha, rgba[channel]);
        target[channel] = value.round().to_u8().unwrap_or(0);
    }
    target[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::capture;
    use iris_live_stt_presentation::Screen;
    #[test]
    fn captures_real_egui_paint_to_png_without_display() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::temp_dir().join(format!("iris-ui-{}.png", std::process::id()));
        capture(&path, Screen::Home)?;
        let image = image::open(&path)?.to_rgba8();
        assert_eq!(image.dimensions(), (850, 670));
        assert!(image.pixels().any(|pixel| pixel[0] > 45));
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn captures_settings_with_live_preview_control_without_audio_hardware()
    -> Result<(), Box<dyn std::error::Error>> {
        let path =
            std::env::temp_dir().join(format!("iris-settings-ui-{}.png", std::process::id()));
        capture(&path, Screen::Settings)?;
        let image = image::open(&path)?.to_rgba8();
        assert_eq!(image.dimensions(), (850, 670));
        assert!(image.pixels().any(|pixel| pixel[0] > 45));
        std::fs::remove_file(path)?;
        Ok(())
    }
}
