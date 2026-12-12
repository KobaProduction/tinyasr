# Iris Live → Rust: migration contract

Status: **local Rust platform preview integrated, Android APK/device acceptance outstanding**.
The mandatory dependency contract is [`docs/architecture.md`](architecture.md);
strict local Clippy/structural checks are in [`docs/development.md`](development.md);
Blazer-style release channels and signing are in [`docs/releases.md`](releases.md). Checked against
[KobaProduction/Blazer](https://github.com/KobaProduction/Blazer) `main` on
2026-12-09, including its `AGENTS.md`, `README.md`, `Cargo.toml`,
`docs/frontend.md`, `src/platform/android/bridge.rs`,
`src/presentation/client-ui/view/theme.rs` and
`src/infrastructure/app_updates.rs`.

## Reference: what Blazer actually provides

Blazer is a Rust VPN product, not an ASR engine. Its reusable design is:

- `src/domain` → pure values and invariants; no OS/UI dependencies.
- `src/application` → use cases and ports; typed commands and results.
- `src/infrastructure` → persistence, HTTP and operating-system adapters.
- `src/client-core` → single authoritative session, serialized commands,
  cached state snapshots and change notifications to renderers.
- `src/presentation/shared` and `src/presentation/client-ui` → localized,
  adaptive egui screens and shared widgets; no duplicated platform UI.
- `src/platform/android` → Rust process bridge with a small Java/JNI host,
  Android services, rendering surface and platform-specific installer.

Blazer uses `egui/eframe` for Windows and a native renderer on Android. Its
mobile layout, theme and localization demonstrate patterns to study, **not**
Blazer product screens to copy verbatim. Existing VPN protocols and BlazeCore
must not be pulled into Iris Live.

Blazer's updater has **two parts**: shared GitHub release/manifest identity and
hash verification in `src/infrastructure/app_updates.rs`, and Android-specific
`AndroidUpdates.java`, `UpdateFeed.java` and `UpdateInstaller.java`. The Android
host handles the system PackageInstaller confirmation. Reuse this separation,
not its Blazer package IDs, APK filenames or VPN release channels.

The Blazer application's Rust code is MIT. The current tinyasr engine and its
linked Android deliverables have GPL-3.0-or-later obligations. Verify license
compatibility and redistribution of sources before incorporating common code.

## Target Iris Live package boundaries

| Layer | Planned ownership | Do not put here |
| --- | --- | --- |
| `rust/src/domain` | Session ownership and state invariants, recognition language set, transcript identity and revisions | JNI, Android context, egui, `AudioRecord` |
| `rust/src/application` | `Start`, `Pause`, `Resume`, `Clear`, `Stop`, model load, file/stream transcription, update-check orchestration; typed ports and progress snapshots | Android permissions and activity callbacks |
| `rust/src/infrastructure` | tinyasr Rust engine adapter, encrypted local settings, cancellable file/HTTP updates, release manifests | UI or Android view instances |
| `rust/src/client-core` | One serialized ASR engine owner, bounded commands, cancellation and pending handoff, monotonic snapshot revisions | Multiple concurrent accesses to a native model handle |
| `rust/src/presentation/shared` | English/Russian localizations and platform-neutral screen state | Android `InputConnection` |
| `rust/src/presentation/client-ui` | Adaptive egui application screens: packs, files, Live, results, updates | System IME and sideload permissions |
| `rust/src/platform/android` | Small `Activity`, `InputMethodService`, `RecognitionService`, `AudioRecord`, `MediaCodec`, JNI callback, clipboard, system installer, foreground-service constraints | ASR decoding or business policy |
| Future `rust/src/platform/windows` | Desktop entrypoint, audio adapter, file dialogs, signed updater | Android APIs |

**Important limitation:** Android *requires* platform entrypoints and a real
`InputMethodService`/`InputConnection` to type into other apps. “Thin Android”
means those interfaces and screen-awake/permission controls stay at the OS
boundary; putting egui in charge of IME text insertion would be incorrect.
The egui UI is the primary app interface, while a compact native Android IME
view can remain the accessibility-/editor-compatible adapter until a shared
custom renderer is verified on physical phones.

## Session / capture contract (before performance work)

- Exactly one owner holds the microphone/native ASR handle at a time:
  `ActivityLive`, `ActivityNote`, `VoiceKeyboard`, `RecognitionService`.
- A backgrounded Activity **releases** the microphone. The native worker must
  acknowledge session teardown before a queued IME session starts; merely
  unloading a model does not release an active mic and queueing a second
  native job behind an indefinitely running job never fixes contention.
- When the user leaves main Live, finalize and preserve already committed
  words locally. When leaving a WAV recording, close it and offer later
  transcription; never transcribe in the background without consent.
- A paused IME does not hold a microphone; Resume starts the next segment in
  the same editor. Stop/Close cancels pending requests and releases native
  state. The settings/cursor callbacks are not Stop events.
- `ModelStore` may cache one model, but must never expose its native handle
  across concurrent threads. No parallel tinyasr sessions until the engine's
  ownership and throughput constraints are re-evaluated. Parallel *workers*
  do not imply thread-safe use of a model handle.
- App Live can keep its own visible Activity screen awake during recording;
  the flag must be removed immediately on stop, background, permission loss or
  inactivity. The IME makes a scoped `View.setKeepScreenOn()` request while
  visible and listening; it **cannot promise** to keep an unrelated host
  Activity awake on every Android ROM. A screen-off/background microphone
  service is a separate, privacy-sensitive feature requiring explicit UX,
  notification and Android microphone foreground-service rules.
- Android may silence one of two simultaneous microphone recorders. No Rust
  rewrite changes this Android policy. A capture-policy callback must notify
  the user and discard muted data, with recovery when input is restored.

## Current locally implemented Rust layers

The workspace now contains working pure Rust domain, application, infrastructure,
client-core, shared presentation and egui 0.37 view crates, plus platform
entrypoints under `rust/src/platform/{windows,android}`. The Rust tinyasr
`Models` and `Session` objects are confined to one `NativeRecognizer` worker;
Android/Windows consumers never receive a raw native model handle. Portable
16kHz mono resampling and a transactional `redb` settings store have their
own tests. The command queue is bounded with a reserved urgent stop slot;
revisions and event notifications replace repeated UI polling.

The Windows desktop is an `eframe::App` with a WASAPI/CPAL microphone and
local settings/models. Settings now provides a meter-only microphone preview
that reuses the WASAPI -> production resampler path but does not dispatch PCM
to ASR; it is scoped to the Settings page and requires no selected model. The native x64 MSVC release build and GUI smoke test
passed on KOBA-LAPTOP. A separate live WASAPI test received real audio samples
without retaining their content; pinned tinyasr **TZF3** EN/RU/UK and Silero
VAD loaded and decoded a silent PCM frame. The full local
WASAPI -> resampler -> ASR worker hardware test also passed without recording
the sampled audio. The Windows UI displays the default microphone and live
peak meter, while the app automatically chooses the known EN/RU/UK pack when
no prior preference exists. Stable/Nightly settings/models
live in distinct folders selected from installation metadata. **Speech
recognition from live spoken input, installer execution, signing, rollback
and automatic updates have not been accepted on hardware.**

Android's optional `rustPreview` build type now has a Rust egui EGR2 packet
renderer, OpenGL ES2 Java surface and input forwarding, JNI exports,
transactional preferences and the original Android `MicCapture` OS adapter.
PCM16LE is converted into normalized floats in Rust, without Java-side
float[] allocations. The model path is shared with the existing IME
(`filesDir/tinyasr`) and Full flavor's bundled model provisioning is
scheduled off the Android UI thread. The existing MainActivity/IME remains
the functional, signed Android application.

The `rustPreview` Activity has now been **compiled into a real ARM64 debug
APK** on KOBA-LAPTOP, using the native Rust `.so`, Android NDK, JDK 21, CMake
and Gradle 8.7. `aapt` verifies one launcher (`RustSpeechActivity`) and
`apksigner` verifies a debug certificate; the legacy Activity retains audio
share/open handlers and system IME entrypoints. **No Android device or emulator
run, microphone/GPU/IME acceptance, Stable signing or installer upgrade has
been performed.**

The shared egui screens already render in a headless 390px/750px/1200px test
with models, dictation, settings and RU/EN. The updates UI explicitly marks
unintegrated platform installation rather than performing fictitious checks.
Stable/Nightly release-manifest logic is implemented. Publishing is now
authorized: pushes to `main` and `stable` publish Nightly and Stable,
respectively, following successful packaging. No extra publication flag.

Run the offline strict Rust quality gate (including the release-version domain):

```bash
bash scripts/verify-rust.sh
bash scripts/verify-local.sh
```

New Rust functions must satisfy Clippy cognitive complexity ≤20, pedantic,
nursery, no unwrap/panic/expect and the **Briareus V1** AST limits (20
production / 35 test scores). The gate checks only first-party Iris Live
crates, never reformats the pinned GPL tinyasr vendor. Development uses direct main commits and rolling Nightly releases;
selected commits are promoted to stable for immutable downloads.

## Next migration gates

1. **Android physical acceptance and renderer parity** — local Rust/Java
   Activity, EGR2 egui renderer and microphone adapter sources are compiled
   into the `rustPreview` debug APK; physical device checks are still required.
   Verify touch, DPI/insets, fonts, model provisioning, microphone permission,
   audio arbitration and retained host IME behavior before enabling production.
2. **ASR parity/device gate** — the pinned tinyasr Rust decoder now runs on a
   single worker with typed streaming events. Compare its accuracy, model loads,
   Auto/Manual languages, long dictation, microphone silencing and editor
   behavior against the installed Android app and real Windows hardware.
3. **Shared GUI/Windows gate** — common egui 0.37 screens exist and render
   headlessly. A native Windows release binary and responsive GUI startup are
   verified. Next test actual microphone/ASR functionality, Windows installation,
   model import and platform update installer. Retain the
   Android voice-only IME shell until accessibility, cursor/composition and
   keyboard switching pass device acceptance.
4. **Updates and releases** — local Stable `vX.Y.N`, Nightly `X.Y.N`, release
   manifest and verified Android installer identity have initial contracts and
   workflow source. Keep Android Stable package IDs (`dev.tinyasr.app`,
   `.core`), **original persistent signing certificate** (active neutral secret
   `ANDROID_RELEASE_SIGNING_BUNDLE`; the historical secret is no longer used), and
   strictly increasing `versionCode`. Nightly uses separate package IDs.
   The release system has been reset to the 0.1.N version line; no old
   updater bridge or installed-client migration is maintained. Stable packages
   and rolling Nightly are published as separate GitHub Releases after CI
   builds. Native device installation remains a separate acceptance task.
   Future Windows installers have separate signing and OS acceptance.
5. **Desktop** — add a Windows recording adapter, file/clipboard APIs and
   offline model packaging, sharing the same session coordinator and UI state.
6. **Physical acceptance** — test Android lifecycle, 10+ min dictation, real
   host editor focus/cursor transitions, pause/resume, Android API recognition
   callers, screen idle, screen recorder microphone arbitration, large-font UI,
   updater install/rollback and memory/battery pressure. Run the independent
   desktop platform gate; a working Rust unit test alone proves none of these.

## Decisions deliberately not made yet

Do not migrate the entire application in one commit or fork Blazer into this
repository. No additional foreground microphone service has been authorized;
no periodic update checks are enabled. UI accent/corner geometry can be
re-evaluated after native Rust widgets have real Android screenshots. Focus
and active audio ownership should be fixed before introducing a second engine
process, parallel decoders or a desktop service.

## Linux developer host, 2026-12-12

A separate `rust/src/platform/linux` adapter is now integrated without
introducing an independent GUI/ASR implementation. It reuses the production
Rust `SpeechApplication`, serialized `ClientHandle`, `NativeRecognizer`,
`RedbSettingsStore`, `SpeechView` and `PcmResampler`. This target is
**local-developer only**, with GUI source/model import, a PulseAudio/PipeWire
input via `parec`, optional PCM16/tone injection, in-settings Peak/RMS preview
and headless software screenshots. OS-specific text injection, tray, and OSD
remain Windows-specific. The existing Windows/Android release manifest is
unchanged. See [Linux development](linux-development.md) for precise tested
and untested claims and commands.
