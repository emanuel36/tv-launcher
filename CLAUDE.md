# TV Launcher

Fullscreen game launcher for Windows, in Rust, driven by a gamepad. A tap on the Xbox button opens
it, and it opens by itself on the displays the user chose. `tv-launcher` is a working name.

## Read first

1. `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`: the approved design.
2. `docs/decisions.md`: what the user asked for, chose and rejected, and why.
3. `docs/research.md`: technical facts, with sources and what is still unverified.
4. `docs/windows-checks.md`: what to test on the Windows PC before coding, with fallbacks.
5. `docs/mockups/prototype.html`: every screen, interactive. Open it in a browser.

## Status

The seven phases of `docs/superpowers/plans/2026-12-28-roadmap.md` are done: the launcher lists the
installed games with their art, opens one, comes over it when called, closes it and changes to
another. It opens by itself on the chosen displays, with their best picture and the sound there, and
undoes it afterwards. The settings, choose games, add game and the card of the controllers are there
too, and so is an icon in the tray. Tried with fake games and with the user's four games, with a
simulated controller and with the monitor as the TV. It sleeps, shuts down, starts with Windows and
installs itself. The TV, the real controller, a real sleep and a real shutdown have not been tried
with it.

- `crates/core`: logic without Windows calls. `crates/agent`: background process. `crates/ui`:
  interface.
- Build with `CARGO_TARGET_DIR` set to a short path outside the repository, as long paths fail.
- `tv-agent prove-return --case <game-end|game-end-covered|game-running> --runs <n> --log <file>`
  repeats the return proof, after `cargo build -p tv-agent --bins --examples`. It takes the screen
  and clicks its own window.
- `tv-agent` runs the launcher, or shows it if it is already running. `tv-agent --quit` ends it.
  `tv-agent list` shows the games it finds.
- `tv-agent prove-round-trip --case <case> --runs <n> --log <file>`, in release and built the same
  way, repeats the whole trip with fake games. The cases are `steam`, `folder`, `slow`, `minimized`,
  `crash`, `timeout` and `resume`. It takes the screen and presses keys.
- `tv-agent prove-during-game --case <case> --runs <n> --log <file>`, in release, proves what the
  controller does during a game. `tv-agent help` shows the cases. The case `real` opens a game of
  this PC, so ask the user first.
- `tv-agent displays [--auto <number> <on|off>]` lists the displays, and chooses where the launcher
  opens by itself. `tv-agent --background` starts it without showing anything.
- `tv-agent prove-tv --case <case> --runs <n> --log <file>`, in release, proves the TV session with
  the monitor as the TV. It takes the screen and changes the mode and the sound, which it puts back.
  The case `awake` also changes the time to turn the screen off.
- `tv-agent prove-screens --case <case> --runs <n> --log <file>`, in release, goes through the other
  screens with a simulated controller. The cases are `settings`, `choose`, `search`, `add`,
  `first-use`, `hide` and `tray`. It takes the screen, and `add` uses a letter of a drive for a
  moment.
- `tv-ui --bench <seconds> --games <n> --size 3840x2160 --log <file>`, in release, repeats the 4K
  measurement.
- `tv-launcher.exe` is the launcher without a console. `--install` puts it on the PC of the user, so
  ask first, and `--uninstall` removes it. With `--power <file>`, sleep and shut down only go to the
  file.
- `tv-agent prove-finish --case <power|startup|install|saves> --runs <n> --log <file>`, in release,
  proves that, with a name of its own in the registry and in the Start menu. The first two take the
  screen. What happens when Windows ends or wakes up are the cases `end`, `kept` and `wake` of
  `prove-tv`.
- The user does not want tests that need them to click or to use the controller.

## Working with the user

- **Chat:** reply in Portuguese, short and objective. Everything in the repository is in English;
  Portuguese and Spanish are only languages of the launcher itself.
- **Ask** when there are several valid options; do not assume.
- **Scope:** do what was asked. List other ideas at the end; add nothing on your own. The product
  must stay simple, clean and limited to what they need.
- **Design changes:** show three visual options before refining one.
- **Tests:** run the tests for what changed, and the full suite once at the end.
- **Git:** Conventional Commits, subject up to 50 characters, body lines up to 72. Never push,
  merge or delete a branch unless asked. Commit with the personal GitHub noreply email.

## Code

- Lines up to 100 characters. Documentation comments on non-trivial public items.
- User-facing text goes through translation from the first screen: English, Portuguese and
  Spanish, following the system language by default.
- Never commit secrets or cover art files. The screenshots in `docs/images` are the exception.
