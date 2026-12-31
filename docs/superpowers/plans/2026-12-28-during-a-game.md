# During a Game Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** With only the controller, go from a game to the launcher and back, close the game, change
to another one, and open the launcher again after leaving it.

**Architecture:** the agent stays running and reads the controller all the time. Pure code in `core`
turns samples into presses and calls (a tap on Xbox, or Menu + View for 1 s), and decides what a
call does. `Session` gains the states of closing a game. The interface gains the menus of the
prototype. A fake controller, read from a file, lets the proofs run without the user.

**Tech Stack:** what phase 3 uses. No new crates.

**Spec:** `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`, sections "Tap on the Xbox
button" and "During a game"; screens `paused`, `confirmClose`, `closing`, `frozen` and `switchGame`
in `docs/mockups/prototype.html`; checks B6 to B9, D4 to D6, D8 and D10 in `docs/windows-checks.md`.

## Scope

**In:** Xbox tap, Menu + View, Resume, Close game, Force close, closing one game to open another,
Exit with the agent still running, and the window of Steam over the opening screen.

**Left for later, on purpose:**
- **Phase 5:** minimizing with the mouse, and everything about displays.
- **Phase 6:** X, Menu and View on the main screen, and the low battery warning.
- **Phase 7:** Sleep and Shut down with a game open; starting with Windows; no console window.
- **Not planned:** following games opened outside the launcher, as D10 suggests.

## Proposed, to be approved with this plan

1. **A game that answers but stays open.** The prototype only has "isn't responding". Many games
   ask "Quit?" in their own picture, which looks the same as silence from outside. After 10 s, a
   game that still answers Windows shows "{} is still open", with See the game, Keep waiting and
   Force close.
2. **A game that Windows protects.** If Force close is denied, the message says so and offers to go
   back to the game.
3. **The window of Steam** ("Starting game"): the opening screen covers it. If the same window is
   still there after 10 s, it is uncovered, as it may be a question. No way to turn it off was
   found.
4. **Force close opens the game's processes to end them,** as Task Manager does. This is the only
   exception to `PROCESS_QUERY_LIMITED_INFORMATION`, and only after the user chooses it.

## Global Constraints

- Everything in the Global Constraints of `2026-12-28-basic-use.md` still applies, with the
  exception in item 4 above.
- When the user calls the launcher, a simulated key is only sent if no game runs and what is in
  front is neither in full screen nor from the folder of a listed game. Otherwise it is minimized.
- The launcher acts on no other input while it is not in front.
- Times: tap up to 600 ms; Menu + View 1 s; 10 s for a game to close; 5 s without processes means it
  ended.
- The safe option is the first of each menu: Resume, Cancel or Keep waiting.
- The fake controller only exists with `--pad <file>`, and only the agent reads it: nothing of it
  reaches a game.
- **TAKES THE SCREEN**, **OPENS A GAME** and **CHANGES THE SYSTEM** mark the steps that say so in
  the
  chat right before.

## Review Focus

1. Steam repeats the controller as a second one while a game runs: one tap must not open and close
   the menu at once, nor move two games. Pinned in Task 1.
2. The game ends while its menu, the confirmation or "still open" is on the screen: the main screen
   shows, and nothing is sent to a game that is gone. Pinned in Task 3.
3. "Close it and open the other", but the user answers No in the game and keeps playing: the other
   game must not open hours later, when the first one ends. Pinned in Task 2.
4. A on Resume is still held when the game gets the front: the game must not receive it. Pinned in
   Task 4.
5. Exit with a game open: the time played is saved, and the launcher does not show up by itself when
   the game ends. Pinned in Tasks 4 and 7.

## File Structure

| File | Responsibility |
|---|---|
| `crates/core/src/pads.rs` | All controllers together: presses, calls, no repeats between slots |
| `crates/core/src/call.rs` | Tap and Menu + View of one controller; what a call does |
| `crates/core/src/session.rs` | New states: closing, stuck, and the game that comes next |
| `crates/core/src/game.rs`, `texts.rs` | New messages and texts |
| `crates/ui/src/screen.rs`, `ui/ui/opening.slint` | New menus and the closing screen |
| `crates/agent/src/pad_source.rs` | Where samples come from: XInput or a file |
| `crates/agent/src/signals.rs` | A second start opens the launcher; `--quit` ends it |
| `crates/agent/src/closing.rs` | Asks a game to close, sees whether it asks something, ends it |
| `crates/agent/src/{foreground.rs,launcher.rs}` | Coming to the front when asked; the main loop |
| `crates/agent/src/prove_during_game.rs` | Automatic proof of this phase |

---

### Task 1: Taps, Menu + View and several controllers

**Files:**
- Create: `crates/core/src/{call.rs,pads.rs}`
- Modify: `crates/core/src/{lib.rs,pad_input.rs}`

**Interfaces:**
- Consumes: `pad_input::{PadInput, Sample}`, `game::Button`.
- Produces:
  - `call::Call::{Tap, Hold}`; `call::CallInput::{default, update(&mut self, now: Duration,
    sample: Option<Sample>) -> Option<Call>}`
  - `pads::Pads::{default, update(&mut self, now: Duration, samples: [Option<Sample>; 4]) -> News,
    ignore_held(&mut self), all_released(&self) -> bool}`
  - `pads::News { presses: Vec<Button>, call: Option<Call>, connected: bool }`

**Rules**
- Bits: Xbox `0x0400`, Menu `0x0010`, View `0x0020`.
- `Tap` comes on release, if the button was down for at most 600 ms. `Hold` comes once, when Menu
  and View have been down together for 1 s, and again only after both are released.
- What is pressed in the first sample of a controller, or in its first second, does nothing until
  released: it may be the press that turned it on.
- Between controllers, the same press within 100 ms and the same call within 300 ms count once.

- [ ] **Step 1: Write the failing tests.** In `call.rs`: `a_short_press_is_a_tap` (down at 2 s, up
  at
  2.1 s gives `Tap` once), `a_long_press_is_nothing` (up after 700 ms gives `None`),
  `menu_and_view_for_a_second` (nothing at 0.99 s, `Hold` at 1 s, nothing after; either one alone
  for 3 s gives nothing), `the_press_that_turns_it_on_is_ignored` (down in the first sample, and
  down at 0.5 s, give nothing; a new tap at 2 s works). In `pads.rs`:
  `a_repeated_controller_counts_once` (slots 0 and 2 with the same samples 20 ms apart: one press of
  Right, one `Tap`) and `two_people_can_press_at_different_times` (Right in slot 0, Right in slot 1
  200 ms later: two presses).
- [ ] **Step 2: Run** `cargo test -p tv-core --lib`. Expected: fails to compile.
- [ ] **Step 3: Implement.** `Pads` owns four `PadInput` and four `CallInput`.
- [ ] **Step 4: Run again.** Expected: all pass, with the old tests of `pad_input` unchanged.
- [ ] **Step 5: Commit** `feat: read the Xbox button and Menu + View`

### Task 2: What a call does, and closing a game

**Files:**
- Modify: `crates/core/src/{call.rs,session.rs,game.rs}`

**Interfaces:**
- Consumes: `Call`; `Session` and `Status` as they are.
- Produces:
  - `game::Status` gains `Closing(String)` and `Stuck(String, Stuck)`;
    `game::Stuck::{Frozen, StillOpen, Denied}`
  - `game::ToUi` gains `Call` (the interface is in front) and `Paused` (show the menu of the running
    game); `game::FromUi` gains `Close`, `Switch(String)`, `KeepWaiting` and `ForceClose`
  - `call::Front::{Launcher, Game, FullScreen, Other}`; `call::Reaction::{Nothing, Forward, Show}`;
    `call::react(call: Call, front: Front, status: &Status) -> Reaction`
  - `Session::close(&mut self, now, next: Option<String>) -> bool` (false if nothing runs),
    `asked(&mut self, now)` (the game asks something, so it is running again),
    `check_stuck(&mut self, now, frozen: bool) -> bool` (true when it becomes stuck),
    `keep_waiting(&mut self, now)`, `deny(&mut self)`, `forget_next(&mut self)`,
    `take_next(&mut self) -> Option<String>`

**Rules for `react`**

| Front | Status | Tap | Hold |
|---|---|---|---|
| Launcher | any | Forward | Forward |
| any other | Opening, Closing | Nothing | Nothing |
| Game | Running | Show | Show |
| FullScreen | any other | Nothing | Show |
| Other | any other | Show | Show |

**Rules for `Session`**
- After `close`, 10 s without the end make it `Stuck`: `Frozen` or `StillOpen`. `keep_waiting`
  starts
  another 10 s. `Ended` works from every one of these states.
- `next` survives `asked` for 60 s, so that answering Yes in the game goes on to the other one, and
  answering No does not open it much later. `forget_next` is called when the user goes back to the
  first game or calls the launcher.
- `play` with the id of a closing or stuck game gives `ShowGame` and makes it running again.

- [ ] **Step 1: Write the failing tests.** In `call.rs`: `the_table_of_the_design` (every row above,
  with both calls). In `session.rs`: `ten_seconds_to_close` (`check_stuck` false at 9.9 s, true at
  10 s and only once; `Frozen` or `StillOpen` by its argument), `waiting_more_starts_again`,
  `the_end_counts_while_stuck` (`update` with no processes for 5 s gives `Ended`),
  `the_next_game_waits_for_the_end` (`take_next` is `None` before the end and `Some("b")` after it),
  `the_next_game_is_forgotten` (`close(next b)`, `asked`: `take_next` is `Some("b")` if the game
  ends 20 s later, and `None` if it ends 61 s later or after `forget_next`),
  `seeing_a_stuck_game_resumes_it`,
  `nothing_to_close` (`close` is false when idle and while opening). In `game.rs`, extend
  `messages_survive_the_trip` with every new variant.
- [ ] **Step 2: Run** `cargo test -p tv-core --lib`. Expected: fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run again.** Expected: all pass.
- [ ] **Step 5: Commit** `feat: decide what a call does and how a game closes`

### Task 3: The menus and their texts

**Files:**
- Modify: `crates/core/src/texts.rs`, `crates/ui/src/{screen.rs,app.rs}`,
  `crates/ui/ui/{main.slint,opening.slint}`

**Interfaces:**
- Consumes: the messages and states of Task 2.
- Produces: `View::Closing(usize)`; `Opening` in Slint gains `in property <string> note`.

**Texts** (English / Portuguese / Spanish)

| `Text` | Words |
|---|---|
| `IsOpen(name)` | {} is open / {} está aberto / {} está abierto |
| `CloseGame` | Close game / Fechar o jogo / Cerrar el juego |
| `SeeOtherGames` | See other games / Ver outros jogos / Ver otros juegos |
| `CloseQuestion(name)` | Close {}? / Fechar {}? / ¿Cerrar {}? |
| `MayLoseProgress` | Unsaved progress may be lost. / O progresso não salvo pode se perder. / Se puede perder el progreso no guardado. |
| `ClosingGame` | Closing the game / Fechando o jogo / Cerrando el juego |
| `NotResponding(name)` | {} isn't responding / {} não respondeu / {} no responde |
| `ForcingDoesNotSave` | Forcing it to close ends the game right away, without saving. / Forçar o fechamento encerra o jogo na hora, sem salvar. / Forzar el cierre termina el juego al instante, sin guardar. |
| `MayBeAsking` | It may be asking something on its own screen. Forcing it to close doesn't save. / Ele pode estar perguntando algo na própria tela. Forçar o fechamento não salva. / Puede que pregunte algo en su propia pantalla. Forzar el cierre no guarda. |
| `KeepWaiting` | Keep waiting / Esperar mais / Seguir esperando |
| `ForceClose` | Force close / Forçar o fechamento / Forzar el cierre |
| `SeeTheGame` | See the game / Ver o jogo / Ver el juego |
| `CannotClose(name)` | Windows doesn't allow closing {} / O Windows não deixa fechar {} / Windows no permite cerrar {} |
| `CloseAndOpen` | Close it and open the other / Fechar e abrir o outro / Cerrarlo y abrir el otro |

**Screens**

| Menu | Title and body | Options | B |
|---|---|---|---|
| Paused | `IsOpen` | Resume, Close game, See other games | main screen |
| Confirm | `CloseQuestion`, `MayLoseProgress` | Cancel, Close game | Paused |
| Frozen | `NotResponding`, `ForcingDoesNotSave` | Keep waiting, Force close | Keep waiting |
| Still open | `StillOpen`, `MayBeAsking` | Keep waiting, See the game, Force close | Keep waiting |
| Denied | `CannotClose` | See the game, Back | main screen |
| Other game | as today | Resume {}, Close it and open the other, Cancel | main screen |

- Closing shows the art of the game at full size at once, with its name, `ClosingGame` under it and
  the moving bar. No button does anything there.
- `ToUi::Call`: on Paused, Still open and Denied, goes to the game; on the main screen, Opening,
  Closing and Frozen, nothing; elsewhere, goes to the main screen, except while a game opens.
- On the main screen, a stuck game looks like a running one: "Running", and A resumes it.
- "Close it and open the other" sends `Switch` and shows Closing of the first game. When it ends,
  the status `Opening` of the second one shows its opening screen.

- [ ] **Step 1: Write the failing tests.** In `screen.rs`, one for each row of the table, with every
  option and B; `a_call_goes_back_to_the_game` (Paused and `Call` give `Play(id)`);
  `a_call_leaves_the_other_menus`; `the_end_leaves_every_menu` (from each menu above, `Ended` gives
  the main screen, and a press after it sends nothing about the old game);
  `closing_ignores_buttons`; `the_other_game_opens_after_the_first` (statuses `Closing(a)`,
  `Opening(b)`: the view goes from Closing of a to Opening of b). In `texts.rs`, extend the test
  that no language is missing.
- [ ] **Step 2: Run** `cargo test -p tv-ui --lib`. Expected: fails to compile.
- [ ] **Step 3: Implement.** The prototype's `launchHTML` has the measurements of the closing
  screen.
- [ ] **Step 4: Run again,** and `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 5: Compare with the prototype. TAKES THE SCREEN** for about a minute: picture each menu
  and Closing in the three languages, driving `tv-ui` by messages. No text may be cut.
- [ ] **Step 6: Commit** `feat: show the menus of a running game`

### Task 4: The agent stays, and answers calls

**Files:**
- Create: `crates/agent/src/{pad_source.rs,signals.rs}`
- Modify: `crates/agent/src/{launcher.rs,foreground.rs,main.rs,system.rs}`

**Interfaces:**
- Consumes: `Pads`, `react`, `Session`.
- Produces:
  - `pad_source::PadSource` (trait, `sample(&self, slot: u32) -> Option<Sample>`), for `XInput` and
    for `PadFile`, whose file has the buttons of slot 0 in hexadecimal; option `--pad <file>`
  - `signals::{listen(impl Fn(Signal) + Send + 'static), send(Signal) -> bool}`,
    `Signal::{Open, Quit}`, with named events; `tv-agent --quit`
  - `foreground::Asked::{ByUser, ByItself}`; `plan(front: FrontKind, game_running: bool,
    asked: Asked) -> Vec<Method>`; `foreground::is_full_screen(HWND) -> bool`

**Rules**
- **Reading:** every 8 ms with the interface in front and 15 ms behind; every 2 s without a
  controller. A tap can take under 100 ms, so 250 ms is not enough.
- **Coming when asked:**

  | In front | Methods, in order |
  |---|---|
  | The running game | Plain, minimize it |
  | Anything in full screen, or from the folder of a listed game | Plain, minimize it |
  | Another window, with a game running | Plain, minimize it |
  | Another window, without a game | Plain, harmless key |

  Without being asked, as when a game ends, nothing changes from phase 3 and nothing but the game is
  minimized. The desktop never is. If the
  interface does not come after 5 tries, the window that was minimized is restored.
- **Full screen:** the window covers its whole display and has no title bar, and is not the desktop.
- **Show** with a game running also sends `Paused`; without one, the interface comes back as it was.
  If the interface is closed, it is opened first.
- **Resume:** `Front` is only sent after every button is released, or after 500 ms.
- **Exit** closes the interface only. The agent goes on following the game and saves its time, and
  does not open the interface when it ends. Starting `tv-agent` again sends `Open` to the first one
  and leaves.
- **Splash:** in the first 30 s of a game, if it has processes but no window, the art stays for up
  to
  3 s before the main screen shows.

- [ ] **Step 1: Write the failing tests.** In `foreground.rs`: `a_call_minimizes_what_is_in_front`
  (each row of the table, and that no list with a game or full screen has `HarmlessKey`). In
  `pad_source.rs`: `reads_buttons_from_a_file` (`0400` is the Xbox button; a missing or half-written
  file keeps the last state). In `signals.rs`: `a_signal_arrives` (with names of the test). In
  `launcher.rs`: `resume_waits_for_the_release`, over a pure `Release::ready(now, all_released)`,
  and `the_art_stays_between_the_windows_of_a_game`, over a pure `Splash::hides_home(now, alive,
  has_window)`.
- [ ] **Step 2: Run** `cargo test -p tv-agent --lib`. Expected: fails to compile.
- [ ] **Step 3: Implement.** `read_pads` becomes a call to `Pads`. Move what follows a game out of
  `launcher.rs` if it passes 700 lines.
- [ ] **Step 4: Run again,** and clippy.
- [ ] **Step 5: Measure. TAKES THE SCREEN** for a few seconds: start the agent, choose Exit, and
  take
  its processor time over the next 30 s with `Get-Process`. Expected: under 1% of one core, or
  0.3 s. Note whether a real controller was connected, as an empty slot is read less often.
- [ ] **Step 6: Commit** `feat: answer the Xbox button from anywhere`

### Task 5: Close a game

**Files:**
- Create: `crates/agent/src/closing.rs`
- Modify: `crates/agent/src/launcher.rs`

**Interfaces:**
- Consumes: `Session::{close, asked, check_stuck, deny, take_next}`; `main_window`,
  `pids_in_folder`.
- Produces: `closing::Closing::ask(pids: &[u32]) -> Closing`;
  `Closing::question(&self, pids: &[u32]) -> Option<HWND>`; `Closing::is_frozen(&self) -> bool`;
  `closing::force(pids: &[u32]) -> Result<(), Denied>`

**Rules**
- **Asking:** `WM_CLOSE` with `PostMessageW` to the main window, once.
- **A question:** a visible window of the game that did not exist before and has at least 200 pixels
  each way. It gets the front, and the session goes back to running.
- **Frozen:** `IsHungAppWindow` of the main window.
- **Force:** `TerminateProcess` for each process in the folder, listed again right before. If one is
  denied and still runs, the session is denied.
- **Next game:** opened when the first one ends, after its time is saved, without the interface
  passing through the main screen.

- [ ] **Step 1: Write the failing tests:** `force_ends_every_process_of_the_folder` (two copies of
  `ping.exe` in a temporary folder, without a window) and `a_new_window_is_a_question`, over a pure
  `is_question(before: &[isize], window: isize, size: (i32, i32)) -> bool` (new and 200x200 is; an
  old one, or 199 pixels, is not). Asking a real window is proved in Task 7.
- [ ] **Step 2: Run** `cargo test -p tv-agent --lib closing`. Expected: fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run again,** and clippy.
- [ ] **Step 5: Commit** `feat: close a game from the launcher`

### Task 6: Cover the window of Steam

**Files:**
- Modify: `crates/agent/src/{launcher.rs,foreground.rs}`, `crates/core/src/session.rs`

**Interfaces:**
- Produces: `foreground::keep_above(window: HWND, above: bool)`; `session::Cover::update(&mut self,
  now, opening: bool, other_in_front: Option<isize>) -> bool`

**Rules**
- While a game opens and the opening screen shows, the interface stays above other windows, without
  taking the front from them. It stops when the game appears, on the message after 60 s, and when B
  leaves the opening screen.
- If the same window stays in front under it for 10 s, it is uncovered until the game appears.

- [ ] **Step 1: Write the failing test** `covers_for_ten_seconds` (true while opening; false after
  the same window was in front for 10 s; another window starts the count again; false when not
  opening).
- [ ] **Step 2: Run** `cargo test -p tv-core --lib`. Expected: fails to compile.
- [ ] **Step 3: Implement** with `SetWindowPos`, `HWND_TOPMOST` and `SWP_NOACTIVATE`.
- [ ] **Step 4: Run again,** and clippy.
- [ ] **Step 5: Commit** `feat: cover the window of Steam`

### Task 7: Proof with fake games (gate A)

**Files:**
- Create: `crates/agent/src/prove_during_game.rs`
- Modify: `crates/agent/examples/fake_window.rs`, `crates/agent/src/{main.rs,prove_round_trip.rs}`

`tv-agent prove-during-game --case <case> --runs <n> --log <file>`, with the stage of
`prove_round_trip` and the fake controller. The fake game writes every key it receives to a file.
Every case also needs that file to be empty.

| Case | What happens | OK when |
|---|---|---|
| `tap` | Tap in the game, then tap again | Launcher in front in 1 s; game back at full size in 1 s |
| `other` | A window covers the running game; tap | Launcher in front in 1 s |
| `full-screen` | Another program in full screen; tap, then Menu + View | Nothing for 2 s; then the launcher |
| `exit` | Exit with a game open; it ends; tap | Time saved; launcher stays closed; the tap opens it in 3 s |
| `close` | Close game | Ended, main screen in front in 7 s |
| `asks` | The game opens its own question | The question is in front in 1 s; Yes ends the game |
| `ignores` | The game ignores the request | "Still open" at 10 s; Force close ends it |
| `hangs` | The game stops answering | "Isn't responding" at 10 s; Force close ends it |
| `switch` | Close it and open the other | The second is in front only after the first ended |
| `switch-no` | The same, and the first game asks and gets No | It stays in front, and its end 61 s later opens nothing |
| `steam-window` | The fake Steam shows a window for 3 s | The interface is above it the whole time |

- [ ] **Step 1: Add to `fake_window`** `--confirm-close`, `--ignore-close` and `--hang`.
- [ ] **Step 2: Write the proof.** It reads the state from the log of the agent and the rest from
  Windows.
- [ ] **Step 3: Run it. TAKES THE SCREEN** in parts of about a minute: 5 runs of `tap`, 2 of the
  others. Expected: every run OK. On failure, stop and find the cause before changing the design.
- [ ] **Step 4: Repeat phase 3:** `prove-round-trip`, 1 run of each of its 7 cases. **TAKES THE
  SCREEN.**
- [ ] **Step 5: Commit** `test: prove what happens during a game`

### Task 8: The user's four games (gate B)

- [ ] **Step 1: Add the case `real --game <id>`:** open, wait up to 60 s for the game, stay 20 s,
  tap,
  Resume, stay 10 s, tap, Close game. If it is still open after 10 s, Force close. The simulated
  controller only reaches the launcher, so the game stays on its first screens and is never
  played. It refuses to start if the game is already open.
- [ ] **Step 2: Run it once for each game. TAKES THE SCREEN, OPENS A GAME,** up to 3 minutes each:
  Split Fiction, Counter-Strike 2, Forza Horizon 6 and EA SPORTS FC 27. Log names of programs, sizes
  of windows and times, nothing else. For each: front in under 60 s, back in the launcher with the
  tap, Resume at full size, closed, and the launcher in front.
- [ ] **Step 3: If a game asks for a sign-in or an update,** do not answer it. Record it, close it
  and tell the user.
- [ ] **Step 4: If a folder game does not start,** its largest program may not be the one that opens
  it: Forza has a separate loader. Ask the user which one they use before changing the rule.
- [ ] **Step 5: Big Picture. TAKES THE SCREEN** for about a minute: open it with
  `steam://open/bigpicture`; a tap does nothing, Menu + View brings the launcher; close it with
  `steam://close/bigpicture`.
- [ ] **Step 6: Commit** `test: prove the four games of the user`

### Task 9: Prepare the PC and record the results

- [ ] **Step 1: CHANGES THE SYSTEM.** Stop Windows from opening Game Bar with the Xbox button, in
  the
  user's own terminal, as the registry seen from this app is a copy. The value does not exist
  today, so the undo removes it.
  ```powershell
  Set-ItemProperty HKCU:\Software\Microsoft\GameBar UseNexusForGameBarEnabled 0 -Type DWord
  # Undo: Remove-ItemProperty HKCU:\Software\Microsoft\GameBar UseNexusForGameBarEnabled
  ```
- [ ] **Step 2: Tell the user** the one thing only they can do: in Steam, Settings, Controller, turn
  off "Guide button focuses Steam". Some people report that Steam still takes the button; Menu +
  View works either way.
- [ ] **Step 3: Fill in** B7, B8, D1 to D6, D8 and D10 in `docs/windows-checks.md`, saying that the
  physical buttons were not pressed. Update `CLAUDE.md`, the roadmap, `docs/decisions.md` with the
  proposals that were approved, and the design with their rules.
- [ ] **Step 4: Run everything:** `cargo test --workspace` and
  `cargo clippy --workspace --all-targets -- -D warnings`. Expected: 0 failed and exit code 0.
- [ ] **Step 5: Commit** `docs: record the phase during a game`

The real Xbox button is first pressed when the user tries the launcher. If it fails, Menu + View
does the same, and the texts that mention Xbox change, as B7 says.
