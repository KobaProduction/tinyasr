#!/usr/bin/env bash
# Linux developer host, independent of signed Windows/Android release artifacts.
set -euo pipefail
cd "$(dirname "$0")/.."
manifest=rust/Cargo.toml
package=iris-live-stt-linux
case "${1:-}" in
  verify)
    cargo fmt --manifest-path "$manifest" -p "$package" -- --check
    cargo clippy --manifest-path "$manifest" --locked --offline -p "$package" --all-targets -- -D warnings -W clippy::pedantic -W clippy::nursery
    cargo test --manifest-path "$manifest" --locked --offline -p "$package"
    cargo build --manifest-path "$manifest" --locked --offline -p "$package"
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- --probe-tone
    ;;
  build)
    cargo build --manifest-path "$manifest" --locked --offline -p "$package"
    ;;
  screenshot)
    output=${2:-rust/target/linux-preview/home-dark.png}
    mkdir -p "$(dirname "$output")"
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- --render-preview "$output"
    ;;
  screenshot-settings)
    output=${2:-rust/target/linux-preview/settings-dark.png}
    mkdir -p "$(dirname "$output")"
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- --render-preview-settings "$output"
    ;;
  probe-tone)
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- --probe-tone
    ;;
  probe-pulse)
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- --probe-pulse
    ;;
  probe-pcm16|transcribe-pcm16)
    test -n "${2:-}" || { echo "Missing raw 16 kHz mono PCM16 file" >&2; exit 2; }
    cargo run --manifest-path "$manifest" --locked --offline --quiet -p "$package" -- "--$1" "$2"
    ;;
  run)
    if [[ -z ${DISPLAY:-} && -z ${WAYLAND_DISPLAY:-} ]]; then
      echo 'Linux GUI requires a graphical desktop session; use screenshot/probe-tone on headless servers.' >&2
      exit 2
    fi
    cargo run --manifest-path "$manifest" --locked --offline -p "$package" -- "${@:2}"
    ;;
  *)
    echo 'Usage: scripts/linux-dev.sh {verify|build|screenshot [PNG]|screenshot-settings [PNG]|probe-tone|probe-pulse|probe-pcm16 FILE|transcribe-pcm16 FILE|run [GUI_OPTIONS]}' >&2
    exit 2
    ;;
esac
