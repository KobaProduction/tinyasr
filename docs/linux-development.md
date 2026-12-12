# Iris Live — Linux development host and evidence levels

Linux is a **first-class local development and diagnostic build**, not an
additional signed/distributed product in the existing Windows/Android release
manifest. The Linux executable reuses the actual Rust domain, use cases,
serialized client-core, tinyasr recognizer, redb settings and responsive egui
presentation. Only OS adaptation belongs in `rust/src/platform/linux`.

## Build and UI inspection

Run from the repository root on Linux with Rust 1.95 and the locked Cargo
workspace. A working X11 or Wayland session, OpenGL/EGL and fonts are needed only to open
the native window. System audio requires a running PulseAudio or PipeWire
Pulse-compatible server and `parec` (`pulseaudio-utils`). These are **runtime**
requirements; normal `cargo check/build/test` and software screenshots require
no sound device, ALSA/X11 headers or graphical session.

```sh
bash scripts/linux-dev.sh verify
bash scripts/linux-dev.sh screenshot rust/target/linux-preview/home-dark.png
bash scripts/linux-dev.sh run

# Open Settings with meter-only capture and the deterministic test tone
bash scripts/linux-dev.sh run --settings-preview --demo-tone

# Capture the actual Settings page through the native window renderer
bash scripts/linux-dev.sh run --settings-preview --demo-tone --screenshot /tmp/iris-live-settings.png
```

The `run` mode checks for `DISPLAY` or `WAYLAND_DISPLAY` before attempting a
window. `--settings-preview` starts the meter-only capture immediately and
opens Settings; it is intended for native UI smoke tests and screenshots. The native egui/Glow build enables both X11 and Wayland backends. Native
screenshots use eframe's
post-render framebuffer capture. For automatic screenshot and exit from a real
X11 session:

```sh
bash scripts/linux-dev.sh run --screenshot /tmp/iris-live-linux.png
```

`--render-preview` / the script's `screenshot` mode is different: it renders
**real shared egui meshes and fonts with a software rasterizer**, for stable
headless layout inspection. It does not assert native window decoration,
GPU/compositor transparency, DPI behavior, font availability from the desktop,
or actual user input. Screenshots are tagged as software previews rather than
native OS acceptance evidence.

The headless software previews are checked in as
`docs/screenshots/linux-preview-home-dark.png` and
`docs/screenshots/linux-preview-settings-dark.png`. The Settings preview uses
the actual Linux platform slot and shows the separate microphone-level action;
these images are deterministic UI references, not native-window screenshots.
The script does not read or modify a Windows/Android installation.

## Audio and ASR probes

The Linux UI includes a source selector between the system PulseAudio/PipeWire
input and a deterministic 1 kHz half-scale test tone. In **Settings → Audio
input**, the separate **Preview input levels** button starts meter-only capture
without requiring a selected ASR model or starting dictation; click again to
release the source. When Live recognition starts, the preview is closed and
PCM reaches the existing serialized application. Peak/RMS are sampled from the
production `PcmResampler`, not hard-coded GUI values. The test-tone is strictly
local and is not microphone hardware acceptance.

A raw PCM16LE file is also supported through `--pcm16 FILE` for native GUI
playback. All input samples must be 16 kHz, mono, signed little-endian 16-bit;
no WAV header. The file adapter handles non-whole callback buffers and treats
end-of-file as a normal end-of-recording, unlike unexpected termination of the
live system source. In the GUI preview, the final PCM packet's levels remain
visible until the user clears the preview; during live capture the meter
updates continuously. An explicit preview displays levels even when passive
meter display in the persistent settings is disabled. The preview is scoped to
Settings and stops automatically when the user navigates away or starts Live.

Commands that do not need a display, microphone, GPU or privileged access:

```sh
bash scripts/linux-dev.sh probe-tone
bash scripts/linux-dev.sh probe-pulse
bash scripts/linux-dev.sh probe-pcm16 /path/to/recording.pcm16
```

Expected reference for a 1-second deterministic 1 kHz tone: Peak approximately
`0.50000` and RMS approximately `0.35354`, no clipped samples. The probe
outputs actual samples processed and verifies silence produces zero values.
`probe-pulse` reads one second from the default PulseAudio/PipeWire source (or
`IRIS_PULSE_SOURCE` when explicitly set), then closes the capture process. It
streams directly through memory; no microphone samples are written to disk.
On WSLg, `IRIS_PULSE_SOURCE=RDPSource` selects the Windows-host microphone
forwarded through the WSLg PulseAudio server. The same source override applies
to the GUI preview. WSLg also supplies native X11/Wayland display variables, so
it can be used for native window screenshots without a separate Linux VM:

```sh
IRIS_PULSE_SOURCE=RDPSource bash scripts/linux-dev.sh probe-pulse
IRIS_PULSE_SOURCE=RDPSource bash scripts/linux-dev.sh run --settings-preview --screenshot /tmp/iris-live-settings.png
```
No speech content is retained by these commands.

For **real tinyasr** decoding with the original pinned TZF3 EN/RU/UK pack and
Silero VAD (explicit network download only during preparation):

```sh
bash scripts/linux-model-fixture.sh
export IRIS_MODEL_DIR="$PWD/rust/target/linux-test-models"
export IRIS_DATA_DIR="$PWD/rust/target/linux-probe-data"
bash scripts/linux-dev.sh transcribe-pcm16 /path/to/recording.pcm16
```

The fixture script pins the source Git revision and checks exact SHA-256 and
length before storing each model in ignored `rust/target/`; it never
replaces an existing mismatched file or downloads anything during routine
builds. The ASR probe uses the real `SpeechApplication`, `NativeRecognizer`
worker and `Finalize` transition. Verified silent input should produce an
empty transcript. Spoken-word **accuracy** requires labeled real speech audio
and WER/CER comparison; a clean build or silent decoding does not prove it.

`IRIS_DATA_DIR` chooses a separate Linux development state. Without this
variable, the native GUI uses `XDG_DATA_HOME/iris-live` or
`~/.local/share/iris-live`. The CLI transcription probe defaults to a dedicated
temporary profile. `IRIS_MODEL_DIR` overrides the model path explicitly; no
Windows Stable/Nightly data directories are migrated or shared.

## Scope and limitations

- Linux uses the same primary egui screens and ASR/PCM engine. Its Linux
  adapter uses `parec` to access a real PulseAudio/PipeWire input, not WASAPI.
- Linux-specific global hotkeys, cross-application text injection, Windows
  OSD, tray lifetime and Windows NSIS updater are **not implemented**. They
  require separate native Linux adapters; the Linux GUI is primarily for
  application UI, model selection/import, audio diagnostics, local transcription
  and reproducible captures, not a feature-complete Windows replacement.
- The current Server environment has no X11/Wayland display, PulseAudio
  server or `/dev/snd`. Therefore its validated level is Linux compile/link,
  headless egui/software screenshot, synthetic audio, and real silent tinyasr
  decoding. Native interactive desktop and physical microphone acceptance
  are **pending** a suitable Linux session. Neither is silently inferred.
- The published release manifest still comprises one Windows Setup and two
  signed Android APKs plus its manifest; no `.deb`, `.rpm`, or Linux updater is
  published or installed by this development workflow.

The general [architecture](architecture.md), [interface](interface.md) and
[quality contract](development.md) remain authoritative.
