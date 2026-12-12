<div align="center">

# Iris Live

by **Koba Production** · Windows x64, Android ARM64 · Linux development build

**Private live speech-to-text on Windows and Android — no account and no audio uploads.**

Captions while you speak · transcribe any audio file · be the phone's dictation engine

[![build](https://github.com/KobaProduction/IrisLiveSTT/actions/workflows/build.yml/badge.svg)](https://github.com/KobaProduction/IrisLiveSTT/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/KobaProduction/IrisLiveSTT?include_prereleases&label=preview&color=2a6fdb)](https://github.com/KobaProduction/IrisLiveSTT/releases)
[![downloads](https://img.shields.io/github/downloads/KobaProduction/IrisLiveSTT/total?color=2a6fdb)](https://github.com/KobaProduction/IrisLiveSTT/releases)
![platform](https://img.shields.io/badge/platform-Android%2023%2B%20arm64-3ddc84)
![engine](https://img.shields.io/badge/engine-tinyasr%20(Zipformer%20RNN--T)-b45)
![license](https://img.shields.io/badge/engine%20license-GPL--3.0-blue)
![offline](https://img.shields.io/badge/network-none-critical)

</div>

---

## Download

Current Windows and Android installers are published through
[**Iris Live Releases**](https://github.com/KobaProduction/IrisLiveSTT/releases).
The product has one clean version line: **0.1** with the third number
automatically assigned from Git (0.1.1, 0.1.2, ...).

Stable releases have permanent tags such as `v0.1.1` and permanent binary
downloads. Each push to `main` replaces the single rolling `nightly` release
with the latest Windows Setup and signed Android Full/Core APKs. Older
Nightly assets are removed. Prior Preview releases and update-compatibility
bridges have been retired; perform a fresh installation.

*Android 6.0+ (API 23), **arm64-v8a**.* Install, grant the microphone when
asked, and use the bundled packs (Full) or import a TZF model and
`silero_vad.onnx` (Core).

## What it does

| Feature | |
|---|---|
| 🎧 **Audio file** | Any file the phone decodes — m4a, mp3, ogg, wav, flac, 3gp… Transcribed with the full-context pass (best punctuation). |
| 🎙️ **Record** | Capture a note, then transcribe it the same way. |
| ⚡ **Live captions** | Engines' streaming mode: committed words stay, the not-yet-final tail is shown in the accent colour and replaced as it firms up. |
| 📤 **Share to Iris Live** | *Share* or *Open with* an `audio/*` file from any app and it transcribes immediately. |
| 🗣️ **Phone speech engine** | Registers an `android.speech.RecognitionService` for apps that use Android's speech API. |
| ⌨️ **Voice input** | Auxiliary voice IME and default-capable voice-only keyboard. Live text appears directly in the active editor. |
| 🌐 **Recognition languages** | One selection per model: Auto (all model languages) or one/more explicit languages; detect only among the selected languages. |
| 🔒 **Offline by default** | Audio and text stay on device. Internet permission is used only when you explicitly check or download an update from GitHub Releases. |
| 💾 **Portable results** | Copy, save a `.txt`, share through the system sheet, or clear the transcript without stopping live capture. The main screen uses compact two-column actions so labels stay readable at larger Android font sizes. |

## Stable and Nightly releases

The current release manifest binds version `0.1.N`, release channel, full
Git SHA, package identity, SHA-256 and exact installer bytes. Android checks
for updates only on user request. The public Nightly is one rolling release;
Stable releases retain all published installer versions. No legacy updater
migration is provided. See [release policy](docs/releases.md).

## Windows desktop preview

The local Rust/egui Windows x64 client uses pinned tinyasr TZF3 models with
Silero VAD. The on-device default microphone is captured through WASAPI and
normalized to 16kHz mono. See [`rust/README.md`](rust/README.md) for verified
model staging and Stable/Nightly model directories. The native Windows EXE and installer are built on GitHub Actions for
each release; GUI installation and real spoken-word recognition still
require hands-on Windows acceptance.

## Linux developer build

The local Rust Linux adapter now compiles to a native **egui/eframe + OpenGL**
application and reuses the Windows/Android domain, model engine and responsive
screens. It supports PulseAudio/PipeWire input, a deterministic test tone,
16 kHz PCM16 file injection, and a microphone-level preview **directly in
Settings**, without navigating to Dictation. An offline command-line probe
calculates Peak/RMS from the production normalization path, and a headless
software renderer exports actual egui draw meshes to PNG even without X11.
This is a **developer/test target**, not a published Linux installer or
replacement for Windows global hotkeys/tray/OSD.

Run `bash scripts/linux-dev.sh verify` to compile/test locally and
`bash scripts/linux-dev.sh screenshot` for a no-display visual reference.
The full [Linux development and evidence contract](docs/linux-development.md)
documents GUI prerequisites, PCM file formats, the `probe-pulse` one-second
live-input check (without writing audio), real pinned model acceptance, native
Settings-preview launch and the tested/not-tested boundaries.

## Windows installation

The Windows installer has a Welcome, License, destination-folder selection,
autostart/launch options, copying, and Finish wizard. NSIS writes the
channel-specific Windows Run key directly and uses only the native Rust
maintenance helper: **no PowerShell interpreters in setup or uninstall**. You choose the
installation directory before any files are replaced; updates reuse it.
Iris runs as a native GUI program without opening a terminal. Closing the
main window leaves the tray and global dictation hotkey resident; choose
**Exit** from the tray menu to end the application.
Uninstall and updates request a graceful shutdown of the installed Iris Live
STT window before changing files. Models, settings and recordings in user data
are preserved by uninstall. See [the Blazer installer parity audit](docs/windows-installer-parity.md).

## Windows global dictation prototype

The Windows client starts dictation with **Ctrl+Alt+Space**; pressing it again
stops the microphone, waits for the ASR finalization and delivers the final
words before closing the overlay. **Ctrl+Alt+P** pauses/resumes independently.
It includes a compact OSD with microphone activity and Pause/Resume/Stop controls, and an
on-demand updater in About. Models supports both local TZF/VAD import and
explicit SHA-256-verified downloads of additional pinned upstream tinyasr
models; microphone sources and optional Peak/RMS capture diagnostics are
managed in Settings. Preliminary words are rendered immediately in the
selected external editor when that editor supports safe caret/selection
verification, then corrected in place; otherwise only finalized text is
inserted. The bottom-anchored responsive OSD shows audio level, elapsed
time, recognized word count, language selection and input-delivery timing,
with Pause/Resume and Stop, a model-processing indicator and an inline editor
for model recognition languages. The OSD uses a compact translucent, rounded surface with a single
waveform/status/action row; user text stays exclusively in the external editor.
The main window uses Koba Production's shared gray light/dark design system,
a compact left sidebar, uniform section spacing, and a frameless native Windows
titlebar with Minimize/Maximize/Restore/Close controls. Narrow layouts use a
compact page selector; close-to-tray semantics are preserved. See the
[interface contract](docs/interface.md).
Editor verification problems pause the session
without closing the OSD. Model recognition languages are stored per model;
interface language is a separate setting. **Native acceptance is still required** for window focus,
long dictation, silent update/UAC and cross-app text delivery. See [voice-input contract](docs/VOICE_INPUT.md).

## Set up voice typing

1. Open Iris Live, select the desired model, and tap **Recognition languages**.
   Choose Auto for all model languages, or Manual to enable the language
   selector (for example English + Russian, without Ukrainian). Auto clears
   and disables that selector. One language pins recognition; several let
   the engine choose among only those languages.
2. The same selection applies to recordings, files, Live, the voice keyboard,
   and RecognitionService. There is no second language selector.
3. Tap **Enable keyboards**, grant microphone access, and enable the desired
   input method in Android settings. **Iris Live voice input** is an auxiliary
   voice IME; **Iris Live voice keyboard** can be made the system default.
   Both are voice-only, with no text keys or secondary transcript field.
4. Selecting the voice IME begins dictation. **Pause** releases the microphone
   and preserves already recognized text; **Resume / Пуск** restarts recognition
   without leaving the keyboard. **Clear Field** clears the active field and
   starts a fresh recognition segment **without stopping the microphone**.
   **Close (×)** cancels the dictation and hides the full voice keyboard, or
   returns to the previous IME in auxiliary mode. Previously finalized words
   remain in the active application field.
5. When the main Activity is recording Live or a WAV note, it requests that
   Android keep its visible screen awake. Leaving the Activity stops its
   microphone and frees the native worker for the keyboard in another app;
   a WAV note interrupted by this transition is offered for transcription on
   return. The active voice keyboard also requests the screen stay awake via
   its visible view, subject to the host app's and OEM's screen-off policy.
6. The voice IME has **no fixed 60-second timeout**. Its native recognizer is
   rotated periodically while recording continues, so long dictations are
   written incrementally instead of repeatedly rewriting the whole transcript.
   RecognitionService remains bounded for third-party Android API clients.
   Editor compatibility and sustained audio capture still require real-device
   testing. If Android gives microphone priority to a screen recorder, the
   keyboard warns that mic input is muted and resumes when the OS allows it.
   For reliable demos, configure the screen recorder to capture internal sound
   or video without microphone audio. English and Russian UI translations
   follow the system locale.

This is not a digital assistant. Some keyboards (including Gboard) use a
private voice-input implementation rather than the standard voice IME shortcut;
use the system switcher in that case. The microphone is not started in password
or non-text input fields. See [voice-input verification](docs/VOICE_INPUT.md).

## Screenshots

<!-- Add files to docs/screenshots/ and uncomment:
<p align="center">
  <img src="docs/screenshots/main.png" width="30%" alt="main screen" />
  <img src="docs/screenshots/live.png" width="30%" alt="live captions" />
</p>
-->

## Engineering contract and Rust migration

**Clean Architecture / DDD is mandatory** for new and migrated Iris Live
code. The authoritative [agent entry map](AGENTS.md),
[architecture](docs/architecture.md) and [local development/quality gates](docs/development.md)
require inward dependencies and strict Clippy cognitive complexity ≤20,
plus an additional Briareus-style structural function analysis.
Validated changes pushed to `main` publish the single rolling Nightly automatically.


The next architecture is now being implemented locally and modeled on the separation used by
[KobaProduction/Blazer](https://github.com/KobaProduction/Blazer): a shared
Rust domain/application/core, egui 0.37 main screens shared by Windows and
Android, and small platform adapters for microphone, IME and updates. New
Rust crates include a real tinyasr decoder adapter, settings storage, event-driven
client-core, UI and Windows/Android platform entrypoints. Read
[`docs/RUST_MIGRATION.md`](docs/RUST_MIGRATION.md) and
[`rust/README.md`](rust/README.md) for precise implementation and test status.
The current signed APK still runs the existing Java/JNI integration. An
optional `rustPreview` Android build type now contains a locally integrated
Rust egui renderer and microphone bridge; its APK **has been compiled and verified structurally, but not device-tested**. See [Rust workspace](rust/README.md). Nothing has been
published or switched over to the Rust GUI.

## Documentation

| Document | What's in it |
|---|---|
| [`docs/IDEA.md`](docs/IDEA.md) | The idea, the architecture, and the design decisions behind it |
| [`docs/RUST_MIGRATION.md`](docs/RUST_MIGRATION.md) | Rust migration, Blazer reference, Android ownership and signing contracts |
| [`docs/releases.md`](docs/releases.md) | Stable/Nightly versions, signed manifest, compatibility and update policy |
| [`docs/development.md`](docs/development.md) | Strict Rust Clippy, AST architecture checks and offline quality commands |
| [`docs/FORENSIC.md`](docs/FORENSIC.md) | How Telegram's on-device transcription was reverse-engineered, step by step |
| [`docs/MODELS.md`](docs/MODELS.md) | Engine and pack reference: sizes, SHA-256, TZF container, architecture |
| [`docs/AGENT_GUIDE.md`](docs/AGENT_GUIDE.md) | Checklist to reproduce all of this on a future Telegram version |
| [`docs/LIVE_VERIFICATION.md`](docs/LIVE_VERIFICATION.md) | Local verification of streaming mode, and how to tell silence from a language mismatch |
| [`docs/download_models.py`](docs/download_models.py) | Fetch the packs from Telegram over MTProto |

## How it works

The recognizer is [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) — a
streaming **Zipformer RNN-T / TDT** model with a **Silero VAD** front end and an
end-of-turn head — built from source for Android and wrapped by a small JNI
bridge (`app/src/main/cpp/tinyasr_jni.c`):

```
file  → MediaCodec → 16 kHz mono f32 ─┐
mic   → AudioRecord ──────────────────┤→ engine thread ─→ tinyasr ─→ text
share → content:// ───────────────────┘        (single thread: the C API
                                                is not thread-safe per object)
```

* **One engine thread.** Every native call for a models handle runs there; the UI
  posts jobs and receives callbacks. All three live entry points share one
  recognition controller. A separate capture thread copies PCM into a bounded
  queue; the owning thread opens, feeds, finishes and frees the session.
* **One resident pack** (~30–40 MB), freed before the next load.
* **Big-core pinning** and the engine's own worker threads, as its header
  recommends (~1.5×).

> **Not Telegram's binary.** Reusing `libtmessages.so` cannot work: its
> `JNI_OnLoad` resolves method IDs on Telegram's own Java classes and aborts the
> process in any other app. The cause, the evidence, and the fix are in
> [`docs/FORENSIC.md`](docs/FORENSIC.md) §6.

## Build from source

```bash
# 1. engine -> static lib + packs (needs git, gzip, rustup)
rustup target add aarch64-linux-android
scripts/build-engine.sh

# 2. app (JDK 17+, Android SDK 34, NDK 27, CMake 3.22.1)
export ANDROID_HOME=/path/to/android-sdk
./gradlew assembleDebug        # -> app/build/outputs/apk/{core,full}/debug/
```

`core` ships the engine only (the historical signed Stable package ID is
`dev.tinyasr.app.core`, so it installs alongside full); `full` bundles
`en-fa`, `en-ru-uk` and `silero_vad.onnx`. Current local debug builds use
`.debug` package IDs so they cannot overwrite the signed Stable app. Both are
guarded by `scripts/check-layout.sh` and Android Lint (0 errors) in CI —
`.github/workflows/build.yml` builds both APKs on every push.

## Getting the models

Every pack Telegram currently serves is attached to
[**Releases**](https://github.com/KobaProduction/IrisLiveSTT/releases) — `en`, `es`,
`fa`, `uz`, `km`, plus `silero_vad.onnx` and `tinylid.bin`. A `core` install
needs just one `*.tzf` and `silero_vad.onnx`.

To fetch them yourself, with your own Telegram account:

```bash
export TG_API_ID=12345 TG_API_HASH=...      # https://my.telegram.org
python3 docs/download_models.py --list                       # catalogue + sizes
python3 docs/download_models.py --lang en,fa,uz,km,es        # download
python3 docs/download_models.py --lang tinylid,silero-vad    # VAD + language ID
```

Verify against the SHA-256 values in [`docs/MODELS.md`](docs/MODELS.md).

## Crash recovery

A native crash can't be caught in Java, so the app is built to survive one:
nothing loads at startup; one pack at a time; an `inflight` marker is written
with `commit()` before every native call, so a marker left behind proves the
previous process died inside the engine and (after two) enables **safe mode**.
**Remove models** clears the packs; **Copy log** puts `tinyasr.log` — including
the native `tinyasr_load: <reason>` line — on the clipboard.

## Keywords

`android` · `speech-recognition` · `speech-to-text` · `asr` · `stt` ·
`offline` · `on-device` · `privacy` · `no-internet` · `transcription` ·
`dictation` · `voice-typing` · `zipformer` · `rnnt` · `tdt` · `silero-vad` ·
`rust` · `jni` · `arm64` · `recognition-service` · `telegram-tinyasr`

## Legal

* **Engine** — [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr),
  **GPL-3.0-or-later**. The prebuilt static library and the sources under
  `third_party/tinyasr/` are that work; distributing this app means complying
  with the GPL. See [`NOTICE`](NOTICE).
* **Model packs** — Telegram documents, redistributed here for convenience.
  Check your own obligations.
* No Telegram code ships in the app.

## Contributing

Issues and PRs welcome — especially reports from real devices (model, Android
version, and the `Copy log` output make a fix much faster). If you add a
language pack or a UI language, mention it in the PR.
