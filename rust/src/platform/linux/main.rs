//! Linux Iris Live native GUI and reproducible PCM test host.
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
mod offscreen;
#[cfg(target_os = "linux")]
mod probe;

#[cfg(target_os = "linux")]
use input::InputSource;
#[cfg(target_os = "linux")]
use iris_live_stt_presentation::Screen;
#[cfg(target_os = "linux")]
use std::{ffi::OsString, path::PathBuf};

#[cfg(target_os = "linux")]
enum Mode {
    Gui(desktop::Options),
    Probe(InputSource, bool),
    RenderPreview(PathBuf, Screen),
}

#[cfg(target_os = "linux")]
const fn gui(
    source: InputSource,
    screen: Screen,
    preview: bool,
    screenshot: Option<PathBuf>,
) -> Mode {
    Mode::Gui(desktop::Options {
        source,
        screen,
        preview,
        screenshot,
    })
}

fn parse_cli(args: &[OsString]) -> Result<Mode, String> {
    match args {
        [] => Ok(gui(InputSource::Pulse, Screen::Home, false, None)),
        [a] if a == "--demo-tone" => Ok(gui(InputSource::Tone, Screen::Home, false, None)),
        [a] if a == "--settings-preview" => {
            Ok(gui(InputSource::Pulse, Screen::Settings, true, None))
        }
        [a, b] if a == "--settings-preview" && b == "--demo-tone" => {
            Ok(gui(InputSource::Tone, Screen::Settings, true, None))
        }
        [a, path] if a == "--render-preview" => {
            Ok(Mode::RenderPreview(PathBuf::from(path), Screen::Home))
        }
        [a, path] if a == "--render-preview-settings" => {
            Ok(Mode::RenderPreview(PathBuf::from(path), Screen::Settings))
        }
        [a] if a == "--probe-tone" => Ok(Mode::Probe(InputSource::Tone, false)),
        [a] if a == "--probe-pulse" => Ok(Mode::Probe(InputSource::Pulse, false)),
        [a, path] if a == "--probe-pcm16" => {
            Ok(Mode::Probe(InputSource::Pcm(PathBuf::from(path)), false))
        }
        [a, path] if a == "--transcribe-pcm16" => {
            Ok(Mode::Probe(InputSource::Pcm(PathBuf::from(path)), true))
        }
        [a, path] if a == "--pcm16" => {
            Ok(gui(InputSource::Pcm(PathBuf::from(path)), Screen::Home, false, None))
        }
        [a, path] if a == "--screenshot" => {
            Ok(gui(InputSource::Pulse, Screen::Home, false, Some(PathBuf::from(path))))
        }
        [a, b, path] if a == "--demo-tone" && b == "--screenshot" => {
            Ok(gui(InputSource::Tone, Screen::Home, false, Some(PathBuf::from(path))))
        }
        [a, b, path] if a == "--settings-preview" && b == "--screenshot" => {
            Ok(gui(InputSource::Pulse, Screen::Settings, true, Some(PathBuf::from(path))))
        }
        [a, b, c, path]
            if a == "--settings-preview" && b == "--demo-tone" && c == "--screenshot" =>
        {
            Ok(gui(InputSource::Tone, Screen::Settings, true, Some(PathBuf::from(path))))
        }
        _ => Err("Usage: iris-live-linux [--demo-tone] [--settings-preview [--demo-tone]] [--pcm16 FILE] [--screenshot PNG] | --probe-tone | --probe-pulse | --probe-pcm16 FILE | --transcribe-pcm16 FILE | --render-preview-settings PNG".into()),
    }
}

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    match parse_cli(&args)? {
        Mode::Gui(options) => desktop::run(options),
        Mode::Probe(source, transcribe) => probe::run(&source, transcribe),
        Mode::RenderPreview(path, screen) => offscreen::capture(&path, screen),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    Err("iris-live-linux must be executed on a Linux host".into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{InputSource, Mode, Screen, parse_cli};
    #[test]
    fn cli_selects_probe_without_opening_a_window() {
        let args = ["--probe-tone".into()];
        assert!(matches!(parse_cli(&args), Ok(Mode::Probe(_, false))));
        let live = ["--probe-pulse".into()];
        assert!(matches!(
            parse_cli(&live),
            Ok(Mode::Probe(InputSource::Pulse, false))
        ));
        assert!(parse_cli(&["--screenshot".into()]).is_err());
    }

    #[test]
    fn cli_selects_settings_meter_preview_without_starting_recognition() -> Result<(), String> {
        use std::{ffi::OsString, path::PathBuf};
        let args = [
            "--settings-preview",
            "--demo-tone",
            "--screenshot",
            "/tmp/iris-settings.png",
        ]
        .map(OsString::from);
        let Mode::Gui(options) = parse_cli(&args)? else {
            return Err("Expected native GUI mode".into());
        };
        assert_eq!(options.source, InputSource::Tone);
        assert_eq!(options.screen, Screen::Settings);
        assert!(options.preview);
        assert_eq!(
            options.screenshot,
            Some(PathBuf::from("/tmp/iris-settings.png"))
        );
        Ok(())
    }
}
