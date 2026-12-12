# Iris Live — Rust-only local quality gate

## Единственный источник правил Briareus: V1

За основу взята **только ветка `v1`** репозитория
[`KobaProduction/Briareus`](https://github.com/KobaProduction/Briareus/tree/v1),
её действующие документы `docs/operations/testing.md`,
`scripts/quality-native/src/rust_structure.rs` и
`scripts/quality-native/src/lib.rs`. Применяется собственный Rust-анализатор
Iris Live, адаптированный к текущему Cargo workspace.

В Briareus V1 структурный анализ на `syn` задаёт следующие *точные* пределы:

| Параметр | Production | Тесты |
| --- | ---: | ---: |
| Структурный branch/nesting score | **20** | **35** |
| Строки тела функции | 80 | 160 |
| Глубина вложенности | 4 | 5 |
| Аргументы | 7 | 7 |

Важно: структурный score в V1 — отдельная AST-эвристика, **не** метрика
`clippy::cognitive_complexity`. Отдельного порога Clippy для когнитивной
сложности Briareus V1 не задаёт. Поэтому для Iris Live установлен
**собственный порог Clippy 20**, согласованный с V1 production score,
но не приписываемый оригинальному репозиторию.

Briareus V1 использует Rustfmt, Clippy `--all-targets -- -D warnings`,
Rust-тесты и собственную проверку структуры функций. В Iris Live
дополнительно сохранены проектные Rust-проверки `pedantic` и `nursery`,
запреты `panic`, `unwrap`/`expect`, `todo`, `dbg!` и `unsafe` внутри domain.
Эти дополнения — **правила Iris Live**, а не заимствование из другой ветки.

## Язык реализации

**Новая кодовая база, Rust-ядро, quality-gates и release tooling — Rust.**
Допускается минимальная оболочка Android на Java/JNI, необходимая для
`InputMethodService`, `AudioRecord` и системного PackageInstaller, а также
обычные декларативные конфигурации и Bash-оркестрация. Новый Python как
язык реализации, генераторов, release/quality-инструментов и новых тестовых
хранилищ не допускается. Существующие исторические Python-скрипты старого
проекта не становятся образцом для переноса или расширения.

Clean Architecture — самостоятельное обязательное правило Iris Live,
описанное в [architecture.md](architecture.md), со ссылкой на универсальный
[AI Agent Workflow](https://github.com/ArthurKoba/ai-agent-workflow).

Для поведения установщика Windows и полной сравнительной матрицы Blazer
см. [windows-installer-parity.md](windows-installer-parity.md). GitHub Windows
Runner проверяет NSIS 3.13, штатное закрытие процесса и установку/удаление
в пользовательской вложенной папке; GUI на ноутбуке проверяется отдельно.

## Interface testing

The shared Rust UI and Windows native caption follow
[interface.md](interface.md). Run focused `cargo test -p iris-live-stt-client-ui`
for appearance, responsive widths and all four pages. Windows CI compiles and
checks the eight safe edge resize regions and caption; only interactive
Windows testing proves Snap, minimize, maximize, double-click and close-to-tray
under native DPI. Koba PC Manager's unsafe Win32 border subclass is not
permitted in Iris.

## Локальная проверка

Из корня репозитория, без публикации:

```sh
bash scripts/verify-rust.sh
bash scripts/verify-local.sh
```

Rust-gate запускает `cargo fmt` только для first-party crates, Clippy с порогом
20, Rust unit-тесты, структурный анализ на `syn`, проверку Cargo-зависимостей
и ABI-smoke для JNI-объявлений. Он не форматирует `third_party/tinyasr`.
JNI-smoke компилирует host `.so` и сверяет 16 JNI-методов с Java-объявлениями;
тестирует EGR2-пакеты, касания, восстановление атласа и PCM16-конвертер.
Это не подменяет сборку `aarch64-linux-android`, компиляцию нового Java Activity
или реальный тест на устройстве. Вариант `rustPreview` проверяется статически
через `scripts/check-rust-android-variant.sh`.
Полный локальный gate дополняет их проверкой версионирования Stable/Nightly,
трёхплатформенного манифеста (два Android APK и Windows x64 Setup),
синтетической транзакции установки/отката с двумя встроенными моделями,
проверкой единого `scripts/pinned-models.json` против источника tinyasr и
всех трёх Windows PowerShell-потребителей,
paginated Nightly asset cleanup (предшественник и часовой grace period)
и текущими Android host-тестами. Дополнительный транспорт обновлений
проверяется адресно с `--features github-updates`; обычный офлайн-гейт
не обращается к GitHub.

Отдельный регрессионный UI-тест в `iris-live-stt-client-ui` проверяет
однострочные заголовки и отсутствие горизонтального расширения всех четырёх
разделов при последовательном изменении ширины окна от 130 до 1200 логических
пунктов. При изменениях компоновки запускайте также этот тест; сборка Windows
проверяется независимо.

Команды не запускают GitHub Actions, не создают релизы и не затрагивают
ключ подписи. Android APK/Gradle/JNI и физическое устройство требуют
отдельной приёмки. Не подменять отсутствие Android SDK успешным Cargo test.

## Защита Git и публикации

Отслеживаемый `.githooks/pre-commit` запускает offline Rust quality gate,
а `.githooks/pre-push` — полный `scripts/verify-local.sh`. В каждом checkout
нужно использовать `core.hooksPath=.githooks`, не обходить проверку.
Текущая публикационная политика определяется `AGENTS.md` и `docs/releases.md`:
push в `main` автоматически публикует rolling Nightly с Windows и Android;
Linux developer binary и его software screenshots в release manifest не входят.
Локальные Linux-пробы и CI/build без push не публикуют ничего.

## Windows hardware acceptance tests

The default local gate never opens the microphone or requires model downloads.
For an explicit local Windows microphone/model test after verified pinned packs
have been installed, run the intentionally ignored integration tests. They
do not record or upload audio:

```powershell
$env:IRIS_MODEL_DIR = "$env:LOCALAPPDATA\Koba Production\Iris Live\models"
cargo test --manifest-path rust/Cargo.toml --release --locked --offline -p iris-live-stt-infrastructure --lib verified_models_load_and_process_silent_audio -- --ignored --nocapture
cargo test --manifest-path rust/Cargo.toml --release --locked --offline -p iris-live-stt-windows --features desktop --bin IrisLive live_wasapi_input_receives_samples_without_recording_audio -- --ignored --nocapture
cargo test --manifest-path rust/Cargo.toml --release --locked --offline -p iris-live-stt-windows --features desktop --bin IrisLive live_microphone_reaches_rust_tinyasr_without_storing_audio -- --ignored --nocapture
```

The third test checks the actual microphone -> resampler -> model -> ASR
worker path without saving audio. The tests do **not** prove recognition
accuracy with speech, capture in an unfocused window, or long dictation.

For an isolated Windows desktop debug run, set `IRIS_DEV_DATA_DIR` to a new
scratch directory and launch the debug executable:

```powershell
$env:IRIS_DEV_DATA_DIR = "$env:TEMP\IrisLive-debug-profile"
cargo run --manifest-path rust/Cargo.toml --target x86_64-pc-windows-msvc -p iris-live-stt-windows --features desktop --bin IrisLive
```

The override is honored only by debug builds; it never changes the installed
Stable/Nightly data directories in a release binary. Microphone preview does
not require an imported ASR model.

## Windows packaging status

Strict Rust checks include `iris-live-stt-windows-installer`, whose offline
unit tests validate installation identity, owned file paths, SHA-256 and
update-feed channel/version rules. Full Windows NSIS compilation is an
independent platform acceptance gate and is **not** inferred from Rust tests.

## Linux GUI and audio acceptance

The first-party `iris-live-stt-linux` crate is now compiled, formatted, linted
and tested by the ordinary Rust gates. On a headless host, use
`bash scripts/linux-dev.sh verify` and `bash scripts/linux-dev.sh screenshot`
to validate Linux native linkage, PCM diagnostics and actual egui output without
pretending a display or microphone exists. With a Linux session use
`bash scripts/linux-dev.sh run`; the native renderer and PulseAudio microphone
are a separate runtime acceptance level. Pinned model staging and the real ASR
probe are explicitly opt-in: see [Linux development](linux-development.md).
