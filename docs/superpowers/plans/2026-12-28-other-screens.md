# Other Screens Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every screen of the prototype that is left, but those of power: Settings, Known displays,
Choose games, Search, Add game, game options, controller card, low battery, and the three languages
chosen by hand.

**Architecture:** The agent stays the only one that touches Windows and the disk. A thread of its
own finds games, so that the main loop never waits. The interface gets the settings, the games found
and the state of the controllers, decides what each button does in plain Rust, and Slint only draws.

**Tech Stack:** Rust 1.101, `windows` 0.101, Slint ~1.19, as before. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`, sections Known displays, First
use, Choose games, Finding games without a store, Name and images, No games chosen, Language,
Settings: Columns and Controller stats. Looks: `docs/mockups/prototype.html`.

## Global Constraints

- Lines up to 100 characters; repository in English; every text in English, Portuguese and Spanish.
- Buttons of the design: X options, Menu settings, View card, LB and RB categories, Y search.
- A setting is saved at once and works at once, without a restart.
- Programs start off, Steam games start on. Nothing found by a search starts on.
- No number is made up: a controller without battery information shows only what is known.
- A running game never gets a key. Proofs use fake games and a throwaway `--data` folder.
- Names of programs are private: they are only searched in the store if they come from a game folder
  or were chosen by the user. Nothing about them reaches the log.
- What a game's folder contains can be force closed, so a folder with other programs is never one.

## Decided here

1. **Virtual displays** are listed too, with the automatic start off, so that the launcher can open
   by itself when the PC is streamed (Punktfunk). On them, picture and sound are never changed, as
   the streaming program takes care of both. This replaces "Virtual displays are not listed".
2. **Start with Windows** joins the settings in phase 7, with the feature.
3. **Store apps** (`shell:AppsFolder`) are not listed: they have no program to watch.
4. **PlayStation controllers without Steam** are not read: XInput does not see them, and there is
   none here to try. The icons can be chosen by hand.
5. **Attribution of Slint:** a line at the end of the category System, "Made with Slint".
6. **First use:** Choose games also opens once on PCs that already used the launcher.

## Review Focus

1. The settings are changed at the same time by the thread of the displays, by the interface and by
   `tv-agent displays`: no change is lost. Pinned in Task 1.
2. The program added by hand is in a folder shared with others, such as Downloads: closing the game
   must not end them. Pinned in Task 2.
3. The user hides the game that is running, or turns Steam off: the launcher still shows and follows
   it until it ends. Pinned in Task 3.
4. Menu and View held together to call the launcher do not also open Settings or the card. Pinned in
   Task 4.
5. A folder cannot be read, or a drive is empty: Add game shows an empty list and B still works.
   Pinned in Task 2.

## File Structure

| File | Responsibility |
|---|---|
| `core/src/settings.rs` | All the settings, the chosen games and the added programs |
| `core/src/rows.rs` | The rows of Settings: category, values, and how each one changes |
| `core/src/battery.rs` | What is known about a battery, and when to warn |
| `core/src/pad_stats.rs` | Drift at rest and session time of each controller |
| `agent/src/settings_file.rs` | The one way to read and change `settings.json` |
| `agent/src/programs.rs` | Programs of the Start menu and of the installed list |
| `agent/src/browse.rs` | Drives, folders and programs for Add game |
| `agent/src/icons.rs` | The icon of a program, as an image |
| `agent/src/launcher/games.rs` | The thread that finds games, and which ones are shown |
| `ui/src/screen.rs`, `ui/src/screen/{menus,settings,choose,add}.rs` | What each screen shows and does |
| `ui/ui/{keys,settings,choose,add,card}.slint` | Their looks |

---

### Task 1: Settings, rows and one way to change them

**Interfaces — Produces:**
- `Settings` gains `steam: bool`, `sort: Sort {LastPlayed, Name, MostPlayed}`, `icons: Icons
  {Automatic, Xbox, PlayStation}`, `battery_warning: Warning {At20, At10, Never}`, `language:
  Option<Language>`, `reduced: bool`, `large_text: bool`, `sounds: bool`, `is_set_up: bool`,
  `chosen: BTreeMap<String, bool>`, `added: Vec<PathBuf>`. `Known` gains `is_virtual: bool`.
- `Settings::shows(&self, id: &str, from_steam: bool) -> bool`.
- `rows::Row` with `ALL`, `category()`, `label() -> Text`, `values() -> Vec<Text>`,
  `value(&Settings) -> usize`, `set(&mut Settings, usize)`.
- `settings_file::SettingsFile::{new, read, change(impl FnOnce(&mut Settings))}`, cloneable, with a
  named mutex of Windows around read, change and write.

- [ ] **Step 1: Failing tests** in core: `every_row_goes_through_its_values` (for each row with
  values, `set` then `value` gives the same; the first is the default but for the delay, whose
  default is the second), `only_steam_games_start_on`, `turning_steam_off_hides_only_its_games`,
  `virtual_displays_start_off`. In agent: `two_writers_lose_nothing` (two threads, 50 changes each).
- [ ] **Step 2: Implement; the thread of the displays, `Tv::meet` and `displays --auto` use it.** On
  a virtual display, `Worker::apply` only tells `Ready`.
- [ ] **Step 3: Run** `cargo test -p tv-core -p tv-agent --lib`. Expected: all pass.
- [ ] **Step 4: Commit** `feat: keep every setting in one place`

### Task 2: Find programs

**Interfaces — Produces:**
- `programs::found() -> Vec<FolderGame>`: shortcuts of both Start menus with a local program as
  target, then installed programs whose folder has none of those. Without Windows' own, uninstallers,
  help, updaters, links with arguments of other programs, and Steam itself.
- `programs::game_of(program: &Path) -> Option<FolderGame>`: for Add game. `folder` is that of the
  program, or the program itself when the folder is shared (`is_shared(&Path) -> bool`: the root of a
  drive, Program Files, Windows, a folder of the profile, or a folder of `folder_games::ROOTS`).
- `browse::list(folder: Option<&Path>) -> Vec<Entry>`, `Entry {name, path, kind: Kind {Drive, Folder,
  Game, Program, Uninstaller}}`; the largest program of a folder is the Game.
- `icons::save(program: &Path, file: &Path) -> io::Result<()>`, 256 pixels, PNG.
- `processes::is_inside` also accepts a `folder` that is the program itself.

- [ ] **Step 1: Failing tests:** `a_program_in_a_shared_folder_is_followed_alone`,
  `an_uninstaller_is_labeled`, `an_unreadable_folder_is_empty`, `a_shortcut_leads_to_its_program`
  (creates one with `IShellLinkW`), `tools_are_not_listed`, `the_icon_of_notepad_has_256_pixels`.
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Run** the tests of `tv-agent`, and `tv-agent list --all`, which only counts.
  Expected: about 60 programs or fewer, none of Windows, in under 3 s.
- [ ] **Step 4: Commit** `feat: find the programs of the PC`

### Task 3: The agent serves the screens

**Interfaces — Produces**, in `core/src/game.rs`:
- `ToUi::Settings(Box<Settings>)`, `ToUi::Connected(Vec<String>)` (ids of displays),
  `ToUi::Found(Vec<Found {card: Card, is_shown: bool, is_new: bool}>)`, `ToUi::Searched(usize)`,
  `ToUi::Folder {path: Option<PathBuf>, entries: Vec<Entry>}`, `ToUi::Recognized(PathBuf, Card)`,
  `ToUi::Added(Card)`, `ToUi::Pads(Vec<Pad>)` in place of `ToUi::Controller`.
- `FromUi::Set(Row, usize)`, `FromUi::Auto(String, bool)`, `FromUi::Show(String, bool)`,
  `FromUi::SetUp`, `FromUi::Search`, `FromUi::Browse(Option<PathBuf>)`, `FromUi::Look(PathBuf)`,
  `FromUi::Add(PathBuf)`.
- `Card` gains `icon: Option<PathBuf>`; `Button` gains `X, Y, L, R, Menu, View`.

**Behavior:** `launcher/games.rs` has one thread for finding and one for browsing. `Games` only has
the shown ones, sorted as chosen, plus the running one. A search only marks as new what was not known
before. An answer to an older request is dropped by the interface, by its path.

- [ ] **Step 1: Failing tests:** `the_running_game_stays_when_hidden`, `sorts_as_chosen`,
  `a_new_find_starts_off_and_is_marked`, and the new messages in `messages_survive_the_trip`.
- [ ] **Step 2: Implement.** Icons are made for cards without a cover, after the art.
- [ ] **Step 3: Run** all tests. **Step 4: Commit** `feat: serve the settings and the games found`

### Task 4: Controller, battery and card data

**Interfaces — Produces:**
- `battery::Battery {Unknown, Level(u8 0..=3)}`, `Battery::is_low()`, `warning(&[Pad], Warning)`.
- `Pad {slot: u8, battery: Battery, is_wired: Option<bool>, drift: Option<[u8; 2]>, minutes: u32,
  is_last: bool}`; XInput "wired" and "unknown" become `Battery::Unknown` and `is_wired: None`.
- `pad_stats::PadStats::update(now, &Sample) -> ()`, with `drift()`: the largest distance of each
  stick in the last 2 s, only if it never went past 25% in them.
- `PadInput` gives Menu and View on release, and not after both were down together.

- [ ] **Step 1: Failing tests:** `menu_and_view_count_when_released`, `both_together_open_nothing`,
  `a_moving_stick_has_no_drift`, `a_wired_controller_has_no_battery`, `warns_only_on_the_last_level`,
  `never_means_never`.
- [ ] **Step 2: Implement;** `XInputGetBatteryInformation` every 30 s, sent when something changed,
  and each second while the card is open (`FromUi::Watch(bool)`).
- [ ] **Step 3: Run** all tests. **Step 4: Commit** `feat: read what is known of each controller`

### Task 5: What each new screen does

**Interfaces — Produces:** `View::{Settings, Displays, Choose, Searching, Add, Added, Card}` with
what they show, in plain data; `Screens::press` with the new buttons; `Screens::settings()`.

Rules of the prototype, exactly: up and down go through all the rows of all categories; left and right
change the value and wrap; A is the same as right; B goes back to where it was opened; Menu in
Settings and View in the card close them; the Xbox button goes to the main screen from any of them.
Choose games has 7 columns, and down from a full row goes to the last cover of a shorter one. In Add
game B goes to the previous folder, and to Choose games from the drives.

- [ ] **Step 1: Failing tests:** `settings_cross_the_categories`, `values_wrap_and_are_told`,
  `b_returns_to_the_row_it_came_from`, `the_grid_moves_like_the_prototype`,
  `a_toggle_changes_the_count_at_once`, `first_use_opens_choose_games_once`,
  `no_games_offers_to_choose`, `add_game_goes_down_and_up`, `an_uninstaller_cannot_be_added`,
  `hiding_a_game_leaves_the_row`, `the_call_leaves_every_screen`, `a_search_can_be_cancelled`.
- [ ] **Step 2: Implement.** **Step 3: Run** `cargo test -p tv-ui`.
- [ ] **Step 4: Commit** `feat: decide what the other screens do`

### Task 6: Their looks

Measurements of the prototype, in % of the width; `t` is 1, or 1.14 with large text.

| Screen | Values |
|---|---|
| Settings | categories at x 7, size 2.4t, gap 2; rows from x 34 to 93, height 5t, radius 1.3, size 1.9t |
| Choose | title 2.6 at 5, 3.2; tabs 1.6 at y 7.8; covers 11.2 x 16.8, gap 1.93, top 12.4, focus 1.07 |
| Choose | off: brightness 38% (75% focused); check 2.3, `#0a7cff`; footer 1.4 |
| Add | list from 3.6 to 61, top 11.5; art 25 wide at right 7, top 8.5 |
| Card | 29 wide, right 2.6, top 6.2, radius 1.8, `#14161bf5` |
| Toast | top 2, radius 4, `#14161bf5`, icon `#ffb340` |

- [ ] **Step 1: Implement** the Slint files. Animations follow the clock of the launcher, and
  `reduced` makes them instant. Covers of the grid are opened small, by the thread of the images.
  A card without art shows the icon and the name, also in the row of covers.
- [ ] **Step 2: Sounds:** a tick of 60 ms, 520 Hz, made in memory and played with `PlaySoundW`.
- [ ] **Step 3: See it:** each screen, in 1920x1080, in the three languages, with normal and large
  text, next to the prototype. Expected: nothing cut; same layout.
- [ ] **Step 4: Commit** `feat: draw the other screens`

### Task 7: Prove and record

- [ ] **Step 1:** `tv-agent prove-screens --case <settings|choose|search|add|first-use|hide> --runs n
  --log <file>` with a fake controller, in a throwaway folder: goes through the screens and reads
  what was saved. Expected: every case OK, twice.
- [ ] **Step 2:** The older proofs once each; `--bench` with 30 games: at least 99.5% within 16.6 ms.
- [ ] **Step 3:** Checks A5, B5, B10, E3, E4 and E6, `CLAUDE.md`, roadmap, design and decisions.
- [ ] **Step 4:** Full suite, clippy; commit `test: prove the other screens`
