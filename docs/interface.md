# Iris Live — Koba Production desktop interface

This is the owning specification for the **shared** egui client and the
**Windows-only** window chrome. It deliberately follows the established
Koba PC Manager interface, using its verified presentation conventions rather
than introducing a second design system. Reference code and screenshots live
in `KobaProduction/koba-pc-manager`:
`rust/manager/src/presentation.rs`, `rust/manager/src/window_windows.rs`,
`docs/images/overview-{dark,light}.png`, and `docs/images/tray-dark.png`.

## Visual language

- Neutral Koba grayscale in both themes, not large blue filled navigation
  buttons. Dark main surface `#1B1B1B`, dark sidebar `#131313`, muted text
  `#ACACAC`; light main surface `#F6F6F6`, light sidebar `#EBEBEB`.
  Preserve Iris's separate green live-audio signal, never use it for all nav.
- Selected navigation items use `egui::Button::selectable`, not a separate
  filled-button theme. The sidebar is 166 logical points wide with a 10-point
  inset. Buttons have a 31-point minimum height.
- Shared controls have 32-point interactive height, 8-point vertical item
  spacing, 6-point corner radius, and 148-point default combo width. Use the
  same tokens in Windows and the Rust Android preview.
- Each page has one 25-point bold heading, a 12-point header gap, and compact
  grouped sections with 14-point padding. Use explicit label/action rows, not
  arbitrarily nested framed cards. Read-only data remains compact; actions
  stay near the state they change.
- Below 650 points use a compact page selector; at desktop widths the
  navigation stays in the left rail. On Windows the selector lives in the
  titlebar. On Android it stays in the shared content. Main-page content is
  independently scrollable.
- Long data/model/microphone names truncate in compact controls, retain
  readable tooltips, and must not extend window geometry. Buttons/controls
  do not rely on fixed text widths. Respect English and Russian strings.

## Windows native window chrome

`rust/src/platform/windows/window_chrome.rs` owns only native caption
presentation and window-edge resizing. The eframe root viewport is
undecorated; a 38-point titlebar offers a draggable title region, double-click
maximize, separate Minimize, Maximize/Restore, and Close buttons with
accessible labels. Close sends `ViewportCommand::Close`, which the existing
DesktopApp coordinator catches and turns into **hide to tray**. Tray Exit
continues to own actual application shutdown.

The PC Manager implementation handles custom borders using Win32 subclassing.
Iris's Rust workspace instead **forbids unsafe code**, so it sends
`ViewportCommand::BeginResize` from eight egui edge/corner hit targets and
`StartDrag` from the caption. This is intentionally a different OS adapter
with the same user-facing purpose. Real Windows acceptance must independently
check resize cursors, Win+Arrow/Snap, drag-to-maximize, 100/125/150% DPI, and
work-area bounds; passing Rust UI tests is not proof of those OS behaviors.

The voice OSD is a separate undecorated, always-on-top child viewport. It
does not contain recognized text. The audio waveform is on the left; elapsed
time and committed word count sit beside the model activity/language control,
with Pause and Finish at the right edge. The main panel is at most 460 × 76
logical points (180 points high for a few recognition languages, or
240 points with scrolling for larger language/dialect packs) and its translucent
rounded surface **must fill the entire native viewport**, including when
Windows scales to 125–200% DPI. No uncovered black strip or clipped language
button is permitted. Transparency uses a zero-alpha renderer clear and a
semi-transparent painted OSD background; the main window retains an opaque
surface. Window compositor support and true translucency need native Windows
acceptance, not only egui layout tests. The OSD must not steal focus from the
target editor. Frame color, control metrics and text colors follow the same
light/dark neutral design system, without changing dictation semantics.

The About page owns the on-demand program updater. The Models page owns both
local file import and user-requested verified downloads of additional models
from the pinned upstream tinyasr revision. Settings owns audio selection and
Peak/RMS diagnostics. Peak is the instantaneous maximum amplitude; RMS is the
root-mean-square signal level. The existing **Show Peak/RMS diagnostics**
preference controls the passive meter during ASR capture. A separate **Preview
input levels** button starts a meter-only WASAPI stream without starting ASR or
touching the transcript; it shows numeric Peak/RMS values and bars, and stops
when toggled off, when Dictation starts, or when the user leaves Settings. It
remains available even when passive meter display is disabled. A closed
microphone never shows stale live levels.

## Linux developer preview and screenshot ownership

The Linux adapter renders the **same** `SpeechView` and neutral Koba Production
palette. Its native eframe window uses conventional Linux decorations while
Windows retains the custom titlebar and OSD. Linux Settings provides a separate
**Preview input levels** action (real input or deterministic tone), so Peak/RMS
can be inspected without starting or interrupting recognition. Headless PNG
artifacts use actual egui meshes but software compositing; they are visual
regression aids, **not** evidence of native X11/Wayland, GPU or microphone
behavior. See [Linux development](linux-development.md).

## Verification levels

1. **Shared layout**: unit tests render all four screens in RU and EN through
   130–1200-point viewports, including shrinking transitions, with no overflow,
   unbroken headings, and stable page selection. Theme tests assert Koba palette,
   corner sizes, and interaction spacing.
2. **Windows source/runtime**: native CI compiles and tests the frameless
   caption and eight resize regions; NSIS installation tests remain separate.
3. **User acceptance**: see the exact Windows app on KOBA-LAPTOP, verify
   desktop and snapped sizes, menu selection, System/Light/Dark changes,
   close-to-tray vs Exit, window controls, and voice OSD. If the machine is
   unavailable, report this step as unverified, not successful.

The reference Koba PC Manager source is MIT licensed, copyright 2026 Koba
Production; see Iris `NOTICE` for the upstream attribution.
