# Tray, icon, settings tabs and PC specs: plan

**Spec:** `docs/superpowers/specs/2026-12-30-tray-icon-and-settings-design.md`. Executed natively,
test first, with one review of everything at the end.

## Tasks

1. **Settings tabs.** `crates/ui/src/screen/settings.rs`, `settings.slint`.
   `Place::Settings { row, on_tabs }` and `View::Settings { on_tabs, .. }`.
   Tests: `lb_and_rb_change_the_category` (wraps, first row), `up_from_the_first_row_goes_to_the_tabs`
   (left and right change it, down returns), `down_stays_in_the_category`,
   `the_tabs_leave_the_displays`. `prove-screens` goes through the categories with RB.
2. **Hints always there.** `app.rs`: the hints depend only on being on the main screen with games.
   The rest timer stays, as it is what hides the battery warning. Repeat the 4K measurement.
3. **Specs.** `tv_core::specs::{cpu, gpu, line}` clean the names, with tests for AMD, Intel, NVIDIA
   and missing parts. `tv_ui::specs::read()` asks Windows, in a thread. `Status` shows the line.
4. **Icon.** `assets/icon.svg` and `assets/icon.ico` with 16, 20, 24, 32, 40, 48, 64 and 256 px,
   put in the three programs by their `build.rs`, with the name "TV Launcher".
5. **Tray.** `crates/agent/src/tray.rs`: `start(look, tell) -> Tray`, `Choice`, removed on drop, put
   back when the taskbar restarts. `ToUi::GoTo(Section)` opens a screen, also in an interface that
   was closed. Tests: the messages of the window reach `tell`; `GoTo` in `screen/tests.rs`.
   `prove-screens --case tray` uses the messages of a click, without the mouse.

## Review focus

- Going to the settings from the tray while a game opens, runs, closes or does not answer.
- The tray during the first use, and with the interface closed by the user.
- The taskbar not ready at sign in, or restarted: the icon comes back.
- Large text and the longest language: tabs and specs are not cut and do not touch others.
- A PC with an unknown processor or without a graphics card of its own.
