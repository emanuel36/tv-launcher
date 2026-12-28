# Technical Proof Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove on the user's PC that the launcher can return to the front after a game and draw the
Showcase at 4K and 60 Hz, using code that the next phases keep.

**Architecture:** A Cargo workspace with pure logic in `core`, the background process in `agent` and
the fullscreen interface in `ui`. The riskiest proof comes first, with a fake game and a fake
launcher window. The carousel is drawn with wgpu into a texture that Slint shows as an image.

**Tech Stack:** Rust 1.101 (MSVC), Slint 1.19 with wgpu 30, `windows` 0.101, `image` 0.25.

**Spec:** `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`; checks D2, D3 and E1 in
`docs/windows-checks.md`.

## Global Constraints

- `slint = { version = "~1.19", features = ["unstable-wgpu-30"] }`; use wgpu only through
  `slint::wgpu_30::wgpu`, never as a direct dependency (crates.io already has 31).
- `windows = "0.101"`. Edition 2024. No other crates than those named in this plan.
- Open other processes with `PROCESS_QUERY_LIMITED_INFORMATION` only. No code injection and no
  memory reading.
- Lines up to 100 characters. Documentation comments on non-trivial public items. English only.
- Never commit cover art or logs. Generate test covers in code.
- Conventional Commits, subject up to 50 characters. Commit with the GitHub noreply email already
  used in the history. Never push.
- Set `CARGO_TARGET_DIR` to a short path outside the repository: this folder's path is too long.
- Tell the user before any step marked **TAKES THE SCREEN**, and wait for their OK.

## Review Focus

1. A game folder whose name starts like another (`Foo` and `Foo 2`): only the right one counts.
   Pinned in Task 1.
2. A game that closes and reopens itself: it must not look finished. Pinned in Task 1.
3. A program other than the game is in front when the game ends: it must not be minimized. Pinned in
   Task 2.
4. The controller turns off while Menu + View is held: no gesture fires. Pinned in Task 3.
5. No games, or one game: the carousel draws nothing, or one cover, without a crash. Pinned in
   Tasks 4 and 5.

## File Structure

| File | Responsibility |
|---|---|
| `Cargo.toml` | Workspace and shared versions |
| `crates/core/src/game_watch.rs` | Decides when a game started and ended |
| `crates/core/src/gesture.rs` | Turns button samples into tap and hold |
| `crates/core/src/carousel.rs` | Position, size and light of each cover |
| `crates/core/src/frame_stats.rs` | Percentiles and verdict of a run |
| `crates/agent/src/processes.rs` | Processes running inside a folder |
| `crates/agent/src/foreground.rs` | Brings a window to the front |
| `crates/agent/src/xinput.rs` | Reads the controller, including the Xbox button |
| `crates/agent/src/prove_return.rs` | Runs and logs the foreground proof |
| `crates/agent/examples/fake_window.rs` | Fake launcher and fake game; never shipped |
| `crates/ui/ui/main.slint` | Fullscreen window with the carousel image and the name |
| `crates/ui/src/renderer.rs`, `carousel.wgsl` | Draws the covers with wgpu |
| `crates/ui/src/main.rs`, `bench.rs` | Window, keyboard navigation and measurement |

---

### Task 1: Workspace and detecting the end of a game

**Files:**
- Create: `Cargo.toml`, `crates/core/{Cargo.toml,src/lib.rs,src/game_watch.rs}`,
  `crates/agent/{Cargo.toml,src/lib.rs,src/main.rs,src/processes.rs}`
- Modify: `.gitignore` (add `/target`)
- Test: unit tests inside `game_watch.rs` and `processes.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: packages `tv-core` and `tv-agent`; `tv_core::game_watch::{GameWatch, WatchEvent}` with
  `GameWatch::new(grace: Duration) -> Self` and
  `update(&mut self, now: Duration, alive: bool) -> Option<WatchEvent>`;
  `tv_agent::processes::{is_inside(folder: &Path, exe: &Path) -> bool,
  pids_in_folder(folder: &Path) -> windows::core::Result<Vec<u32>>}`.

- [ ] **Step 1: Create the workspace** with both packages, and check that `cargo build` ends with
  exit code 0.

- [ ] **Step 2: Write the failing tests of `GameWatch`** (`s` is `Duration::from_secs`, grace 5 s)

```rust
#[test]
fn reports_start_once() {
    let mut w = GameWatch::new(s(5));
    assert_eq!(w.update(s(0), false), None);
    assert_eq!(w.update(s(1), true), Some(WatchEvent::Started));
    assert_eq!(w.update(s(2), true), None);
}
#[test]
fn restart_within_grace_is_not_an_end() {
    let mut w = started_at(s(1));
    assert_eq!(w.update(s(2), false), None);
    assert_eq!(w.update(s(6), true), None);
    assert_eq!(w.update(s(7), false), None);
    assert_eq!(w.update(s(11), false), None);
}
#[test]
fn reports_end_once_after_grace() {
    let mut w = started_at(s(1));
    assert_eq!(w.update(s(2), false), None);
    assert_eq!(w.update(s(7), false), Some(WatchEvent::Ended));
    assert_eq!(w.update(s(8), false), None);
}
#[test]
fn can_start_again_after_an_end() {
    let mut w = started_at(s(1));
    w.update(s(2), false);
    w.update(s(7), false);
    assert_eq!(w.update(s(9), true), Some(WatchEvent::Started));
}
```

- [ ] **Step 3: Write the failing tests of `processes`**

```rust
#[test]
fn matches_folder_ignoring_case() {
    assert!(is_inside(Path::new(r"C:\Games\Foo"), Path::new(r"c:\games\FOO\bin\game.exe")));
}
#[test]
fn does_not_match_a_similar_folder() {
    assert!(!is_inside(Path::new(r"C:\Games\Foo"), Path::new(r"C:\Games\Foo 2\game.exe")));
}
#[test]
fn finds_the_current_process() {
    let exe = std::env::current_exe().unwrap();
    assert!(pids_in_folder(exe.parent().unwrap()).unwrap().contains(&std::process::id()));
}
```

- [ ] **Step 4: Run them.** `cargo test --workspace`. Expected: fails to compile because
  `GameWatch`, `is_inside` and `pids_in_folder` do not exist.

- [ ] **Step 5: Implement `GameWatch` and `processes`.** List processes with
  `CreateToolhelp32Snapshot`; read each path with `QueryFullProcessImageNameW`; skip those that
  cannot be opened. Compare paths by component, not by text prefix.

- [ ] **Step 6: Run them again.** Expected: 7 passed, 0 failed.

- [ ] **Step 7: Commit** `feat: detect when a game starts and ends`

### Task 2: Coming back to the front (gate 1, check D2)

**Files:**
- Create: `crates/agent/src/{foreground.rs,prove_return.rs}`, `crates/agent/examples/fake_window.rs`
- Modify: `crates/agent/src/{lib.rs,main.rs}`
- Test: unit tests inside `foreground.rs`

**Interfaces:**
- Consumes: `GameWatch`, `WatchEvent`, `pids_in_folder` from Task 1.
- Produces: `tv_agent::foreground::{Method, plan(front_is_game: bool, game_running: bool)
  -> Vec<Method>, bring_to_front(target: HWND, game_pids: &[u32]) -> Option<Method>}`, where
  `Method` is `Plain | MinimizeGame | HarmlessKey`.

- [ ] **Step 1: Write the failing tests of the order of methods**

```rust
#[test]
fn running_game_is_minimized_and_gets_no_key() {
    assert_eq!(plan(true, true), [Plain, MinimizeGame]);
}
#[test]
fn another_program_in_front_is_never_minimized() {
    assert_eq!(plan(false, false), [Plain, HarmlessKey]);
    assert_eq!(plan(false, true), [Plain]);
}
```

- [ ] **Step 2: Run them.** `cargo test -p tv-agent foreground`. Expected: fails to compile, `plan`
  not found.

- [ ] **Step 3: Implement `plan` and `bring_to_front`.** `Plain` is `SetForegroundWindow`.
  `MinimizeGame` is `ShowWindowAsync(SW_MINIMIZE)` on the game's window, then `Plain`.
  `HarmlessKey` sends the unassigned key `0xE8` with `SendInput`, then `Plain`; it is never used
  while a game runs, because of anti-cheat. After each one, wait 300 ms and accept it only if
  `GetForegroundWindow` is the target.

- [ ] **Step 4: Run them again.** Expected: 2 passed, 0 failed.

- [ ] **Step 5: Create `fake_window`**, a borderless fullscreen Win32 window with these switches:
  - `--launcher --cycles <n> --game-seconds <n>`: shows "Click to start". The first click starts the
    fake game as a child process. Later cycles start it 1 s after this window is active again.
  - `--game --seconds <n>`: closes by itself. With `--respawn`, it starts a copy of itself 1 s
    before closing, once.
  - `--launcher --cover`: before each game, it also opens a plain window that stays open between the
    launcher and the game, as Steam's window can.
  - Esc closes any of them.

- [ ] **Step 6: Create `tv-agent prove-return --case <case> --runs <n> --log <file>`.** It starts
  the launcher window and never owns a window itself. It logs the time, the program in front,
  whether the launcher was already there, the method that worked and the milliseconds taken. A run
  where the fake game never reached the front is logged as `INVALID` and does not count. The last
  line is `RESULT <ok>/<valid>`. Use a grace of 1 s here, so that 10 runs take about a minute. The
  cases:
  - `game-end`: the game closes by itself.
  - `game-end-covered`: the same, with `--cover`.
  - `game-running`: acts 2 s after the game reaches the front, then closes the fake game.

- [ ] **Step 7: Run the three cases. TAKES THE SCREEN** for about three minutes, one after the
  other; the user clicks once at the start of each and then leaves the mouse and the keyboard alone.
  Start the agent hidden, not from a terminal in front, since a program started by the one in front
  inherits its permission. Expected: `RESULT 10/10` in all three.

- [ ] **Step 8: Decide.**
  - 10/10 with `Plain` or `MinimizeGame`: gate passed.
  - 10/10 only with `HarmlessKey` after the end of a game: gate passed; record it.
  - Anything less: stop, record the log lines and ask the user, as the design requires for D2.

- [ ] **Step 9: Commit** `feat: bring the launcher back to the front`

### Task 3: Xbox tap and Menu + View

**Files:**
- Create: `crates/core/src/gesture.rs`, `crates/agent/src/xinput.rs`
- Modify: `crates/core/src/lib.rs`, `crates/agent/src/lib.rs`
- Test: unit tests inside both new files

**Interfaces:**
- Consumes: nothing.
- Produces: `tv_core::gesture::{Gesture, GestureDetector, GUIDE, MENU, VIEW}`, with constants
  `0x0400`, `0x0010`, `0x0020`, `Gesture` as `XboxTap | MenuViewHold`, and
  `update(&mut self, now: Duration, buttons: Option<u16>) -> Option<Gesture>` (`None` means
  disconnected); `tv_agent::xinput::XInput` with `load() -> windows::core::Result<Self>`,
  `has_guide(&self) -> bool` and `buttons(&self, slot: u32) -> Option<u16>`.

- [ ] **Step 1: Write the failing tests of `GestureDetector`.** Each one starts with the controller
  connected since 0 s and acts from 10 s on, except where stated.

| Test | Samples | Expected |
|---|---|---|
| `short_press_is_a_tap` | `GUIDE` at 10.0, `0` at 10.2 | `XboxTap` at 10.2 |
| `long_press_is_not_a_tap` | `GUIDE` at 10.0, `0` at 10.7 | nothing |
| `press_that_turns_it_on_is_ignored` | connects at 10.0 with `GUIDE`, `0` at 10.2 | nothing |
| `tap_soon_after_connecting_is_ignored` | connects at 10.0, taps at 12.0 | nothing |
| `both_buttons_for_one_second` | `MENU \| VIEW` at 10.0 and 11.0 | `MenuViewHold` at 11.0 |
| `hold_fires_once` | the same, still held at 13.0 | nothing at 13.0 |
| `one_button_alone_does_nothing` | `MENU` from 10.0 to 13.0 | nothing |
| `disconnecting_cancels_the_hold` | both at 10.0, `None` at 10.5, both at 11.0 | nothing |

- [ ] **Step 2: Write the failing test of `XInput`:** `loads_and_reads_all_slots` asserts that
  `load()` succeeds and that `buttons(0..4)` returns without a crash. It must pass with no
  controller connected.

- [ ] **Step 3: Run them.** `cargo test --workspace`. Expected: fails to compile, `GestureDetector`
  and `XInput` not found.

- [ ] **Step 4: Implement both.** A tap is under 600 ms, and the Xbox button is ignored for 3 s
  after a connection. `XInput` loads `xinput1_4.dll` and takes ordinal 100; if it is missing, it
  uses `XInputGetState` and `has_guide` returns false.

- [ ] **Step 5: Run them again.** Expected: 18 passed, 0 failed.

- [ ] **Step 6: Commit** `feat: read the Xbox button and Menu + View`

### Task 4: Carousel positions

**Files:**
- Create: `crates/core/src/{carousel.rs,frame_stats.rs}`
- Modify: `crates/core/src/lib.rs`
- Test: unit tests inside both new files

**Interfaces:**
- Consumes: nothing.
- Produces: `tv_core::carousel::{Placement, layout(count: usize, position: f32) -> Vec<Placement>,
  COVER_WIDTH, COVER_HEIGHT}` with 23.0 and 34.5; `Placement { game: usize, x: f32, y: f32,
  scale: f32, rotation: f32, brightness: f32, alpha: f32 }`, in % of the screen width from the
  center, y down, degrees, sorted from back to front;
  `tv_core::frame_stats::{FrameStats, FrameStats::new(ms: &[f32]) -> Option<FrameStats>}` with
  `p50`, `p99` and `share_within(&self, budget_ms: f32) -> f32`.

- [ ] **Step 1: Write the failing tests of `layout`.** `at(&v, g)` finds the placement of game `g`;
  comparisons allow 0.001.

| Test | Call | Expected |
|---|---|---|
| `selected_is_centered` | `layout(5, 0.0)`, game 0 | x 0, y -3, scale 1, rotation 0, brightness 1 |
| `first_neighbor` | game 1 | x 22.5, scale 0.81, rotation -48, brightness 0.54 |
| `second_neighbor` | game 2 | x 32, scale 0.76, rotation -48, brightness 0.46 |
| `left_side_mirrors` | game 4 | x -22.5, rotation 48 |
| `halfway_is_between` | `layout(5, 0.5)`, game 0 | x -11.25, scale 0.905, rotation 24 |
| `two_games_do_not_loop` | `layout(2, 1.0)`, game 0 | x -22.5; 2 placements |
| `four_games_put_the_extra_on_the_right` | `layout(4, 0.0)` | games 3, 0, 1, 2 at -22.5, 0, 22.5, 32 |
| `at_most_four_on_each_side` | `layout(30, 0.0)` | 9 placements, all with alpha 1 |
| `selected_is_drawn_last` | `layout(5, 0.0)` | the last placement is game 0 |
| `empty_and_single` | `layout(0, 0.0)`, `layout(1, 0.0)` | 0 and 1 placements |

- [ ] **Step 2: Write the two failing tests of `FrameStats`:** `measures_a_run` (for 99 values of
  `10.0` and one of `40.0`, `p50` is 10.0 and `share_within(16.6)` is 0.99) and `needs_a_frame`
  (`FrameStats::new(&[])` is `None`).

- [ ] **Step 3: Run them.** `cargo test -p tv-core`. Expected: fails to compile, `layout` and
  `FrameStats` not found.

- [ ] **Step 4: Implement both.** `d` is `game - position`. With 3 or more games, wrap `d` into
  `[-h - 0.5, count - h - 0.5)` with `h = (count - 1) / 2`. For `a = |d|` of 1 or more, use the
  formulas of the design; between 0 and 1, interpolate in a straight line from the selected values
  to those of `a = 1`. `alpha` is the smallest of 1, twice the distance to each end of the wrap
  range, and `5 - a`; leave out anything at 0 or less. Without a loop, only `5 - a` applies.

- [ ] **Step 5: Run them again.** Expected: 24 passed in `tv-core`, 0 failed.

- [ ] **Step 6: Commit** `feat: calculate the carousel layout`

### Task 5: Drawing the covers

**Files:**
- Create: `crates/ui/{Cargo.toml,build.rs,src/lib.rs,src/renderer.rs,src/carousel.wgsl}`
- Modify: `Cargo.toml`
- Test: `crates/ui/tests/renderer.rs`

**Interfaces:**
- Consumes: `layout`, `Placement`, `COVER_WIDTH`, `COVER_HEIGHT` from Task 4.
- Produces: package `tv-ui`; `tv_ui::renderer::CarouselRenderer` with
  `new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32) -> Self`,
  `set_covers(&mut self, covers: &[image::RgbaImage])` and
  `render(&mut self, placements: &[Placement]) -> wgpu::Texture`; `tv_ui::test_covers(count: usize)
  -> Vec<image::RgbaImage>`, 600x900, each with its own color and a grid.

- [ ] **Step 1: Write the failing tests.** They create a device without a window, draw at 3840x2160
  with plain 600x900 covers (red, green, blue, white, yellow) and `layout(5, 0.0)`, and read the
  pixels back.

| Test | Expected |
|---|---|
| `selected_cover_fills_the_center` | (1920, 965) is red, within 2 per channel |
| `corners_are_rounded` | (1482, 307) is not red |
| `neighbor_is_darker` | (2784, 965) has green 138, within 4, and no red or blue |
| `empty_list_draws_nothing` | with `layout(0, 0.0)`, every pixel read has alpha 0 |
| `reuses_covers_out_of_range_safely` | `layout(7, 0.0)` with 5 covers does not crash |

- [ ] **Step 2: Run them.** `cargo test -p tv-ui`. Expected: fails to compile, `CarouselRenderer`
  not found.

- [ ] **Step 3: Implement the renderer.** Texture `Rgba8Unorm` with `RENDER_ATTACHMENT`,
  `TEXTURE_BINDING` and `COPY_SRC`, premultiplied alpha, 4x MSAA, and two textures used in turns, so
  that Slint never reads the one being drawn. Build mipmaps for each cover. Brightness multiplies
  the stored color, as CSS does. Round corners by 0.9 and draw the shadow, 4 wide and 1.6 down, as a
  soft rectangle behind each cover. For a corner `(u, v)` of a cover, in % of the width:

```text
r  = rotation in radians
px = x + u * scale * cos(r)        // u in [-11.5, 11.5]
py = y + v * scale                 // v in [-17.25, 17.25]
pz = -u * scale * sin(r)           // CSS: positive z comes closer
k  = 95 / (95 - pz)                // send 1/k as w, so that textures are not bent
screen = (50 + px * k, height / 2 + py * k)
```

- [ ] **Step 4: Run them again.** Expected: 5 passed, 0 failed. If only `neighbor_is_darker` fails,
  check the sampled point against the formula before changing the color.

- [ ] **Step 5: Commit** `feat: draw the carousel with wgpu`

### Task 6: Showcase inside Slint at 4K (gate 2, check E1)

**Files:**
- Create: `crates/ui/ui/main.slint`, `crates/ui/src/{main.rs,bench.rs}`
- Modify: `crates/ui/{build.rs,src/lib.rs}`
- Test: unit tests inside `bench.rs`

**Interfaces:**
- Consumes: `CarouselRenderer`, `test_covers`, `layout`, `FrameStats`.
- Produces: the program `tv-ui`; `tv_ui::bench::{Navigation, Navigation::new(count: usize)}` with
  `press(&mut self, now: Duration, direction: i32)`, `position(&self, now: Duration) -> f32` and
  `is_moving(&self, now: Duration) -> bool`.

- [ ] **Step 1: Write the failing tests of `Navigation`:** `moves_one_game_in_380_ms` (position 0 at
  0 ms, 1 at 380 ms, not moving after that); `a_second_press_continues_from_where_it_is` (pressing
  at 100 ms does not make the position jump by more than 0.01 at 101 ms);
  `two_games_stop_at_the_end` (with 2 games, pressing right twice ends at 1);
  `no_games_do_not_move`.

- [ ] **Step 2: Run them.** `cargo test -p tv-ui bench`. Expected: fails to compile, `Navigation`
  not found.

- [ ] **Step 3: Implement `Navigation`** with the curve `cubic-bezier(0.32, 0.72, 0, 1)`, and the
  window: fullscreen, the carousel as an `Image`, the name below it, arrows to move and Esc to
  close. Select the backend with `require_wgpu_30` and take the device and the queue in
  `RenderingSetup`. Ask for a new frame only while `is_moving`.

- [ ] **Step 4: Run them again.** Expected: 4 passed, 0 failed.

- [ ] **Step 5: Add `tv-ui --bench <seconds> --games <n> --size 3840x2160 --log <file>`.** It draws
  the carousel at that size on any monitor, moves without stopping, and logs `p50`, `p99`,
  `share_within(16.6)` and the frames drawn during a final 3 s without movement.

- [ ] **Step 6: Run it in release. TAKES THE SCREEN** for about a minute: 15 s each with 2, 5 and 30
  games. Expected for each: `share_within(16.6)` of at least 0.99 and at most 2 frames while still.
  The monitor is 1920x1080, so this proves the drawing at 4K, not the output to the TV.

- [ ] **Step 7: Show the user** the window with 5 games and ask whether it matches the mockup and
  moves smoothly. If the numbers fail, try 2560x1440 enlarged, as in E1, and ask before using it.

- [ ] **Step 8: Commit** `feat: show the carousel in fullscreen`

### Task 7: Record the results

**Files:**
- Modify: `docs/windows-checks.md` (rows D2, D3, E1), `CLAUDE.md` (Status),
  `docs/superpowers/plans/2026-12-28-roadmap.md`

- [ ] **Step 1: Fill the three rows** with the `RESULT` lines and the frame numbers. D3 is
  `partial`: only a fake game was used. D2 stays `partial` until a real game is tried in phase 3. No
  personal data.

- [ ] **Step 2: Update Status** in `CLAUDE.md`: there is code, which gates passed, and how to build,
  including `CARGO_TARGET_DIR`.

- [ ] **Step 3: Run everything.** `cargo test --workspace`, then
  `cargo clippy --workspace --all-targets -- -D warnings`. Expected: 0 failed and exit code 0.

- [ ] **Step 4: Commit** `docs: record the technical proof`
