# TV Launcher: design

**Status:** approved by the user on 2026-12-24, together with the prototype. Nothing has been tested
on Windows.

Items marked **(proposal)** were decided by the author and approved along with the design. The
interactive prototype with every screen is `docs/mockups/prototype.html`. If it and this text
disagree, the prototype wins on looks and this text wins on behavior.

## Goal

When the PC is on the TV, a launcher opens fullscreen by itself and the user picks a game with the
gamepad. On the desk monitor, nothing shows. It replaces Playnite, which does far more than needed.

**What the user asked for**
- A very modern design that works with 2 or 3 games and with many.
- The selected game highlighted in the center, with its neighbors visible.
- Stats of the connected controller.
- A settings page.
- An interactive screen to choose the games.
- Objective, clean and only what is needed.
- Simpler and more efficient than Playnite, preferably in Rust, for Windows.
- English, with support for English and Portuguese.

**Out of scope:** plugins, themes, metadata editing, a store, the mouse as a main input, other
operating systems.

**It fails if it:** opens on the desk monitor, needs a keyboard on the couch, weighs on a running
game, or leaves the user stuck outside the launcher after closing a game.

## Context from the user

- **Games:** Steam and games without a store. No Epic, GOG, Xbox or emulators.
- **Displays:** the monitor and the TV are never on together. The TV is not OLED.
- **Controller:** model not given; the app must work with Xbox and PlayStation.

## Features of the first version

| Group | Features |
|---|---|
| Open and close | Only on the TV; start on the last game; return when a game closes |
| Open and close | Sleep or shut down from the controller; make way for the mouse |
| Games | Automatic covers; hide; choose games; hours and last session |
| Controller | Battery and connection; hold the Xbox button in a game; several controllers |
| TV and sound | Sound on the TV; best resolution and refresh rate; HDR; navigation sounds |
| Look | Ambient color from the cover; transition when opening a game; clock |
| Language | English and Portuguese |

**Declined:** favorites, jump by letter, random game, video apps, outdated game warning, controller
test page, vibration while navigating, screen saver, video on the selected game.

## Behavior

**Recognizing the TV (proposal):** each new display is asked about once, on that display and with
the controller: "Is this display the monitor or the TV?". Since the two are never on together, the
first run at the desk marks the monitor and the first run on the TV marks the TV. Settings can
change it.

**TV session**
- **Starts** when a display marked as TV becomes active. After the chosen delay, the launcher opens
  on the last played game. The agent saves the current state, moves the sound to the TV, picks the
  highest refresh rate at the native resolution and turns HDR on.
- **Continues** during a game, while the launcher is minimized, and even if the interface closes to
  free memory. Nothing is undone in those cases.
- **Ends** with Exit or when the TV is no longer active. The launcher closes; a running game is left
  alone.
- **Undoing:** the sound goes back at once. Resolution, refresh rate and HDR are saved per display
  and can only be undone while it is active: at once with Exit, or the next time the TV is back if
  it was turned off. The state is kept on disk, to survive a crash.
- A failure in sound, refresh rate or HDR does not stop the launcher from opening.
- **Reopening:** after Exit, Menu + View for 1 s reopens the launcher on the TV. The Start menu
  shortcut opens it by hand on any display. **(proposal)**

**Mouse:** real movement, above a small threshold, minimizes the launcher; any controller button
brings it back. This does not apply during a game. **(proposal)**

**Windows sign-in:** the app only starts after sign-in. If Windows asks for a PIN at startup or
after sleep, a keyboard is needed. That is solved in Windows, not in the app.

**Buttons (proposal)**

| Button | On the main screen |
|---|---|
| D-pad or left stick | Changes game; holding speeds up |
| A | Plays |
| B | Opens Sleep, Shut down and Exit |
| X | Game options: hide |
| Menu | Settings |
| View | Controller card |

**During a game**
- Holding the Xbox button, or Menu + View for 1 s, goes back to the launcher. The Xbox button action
  can be changed; Menu + View always goes back.
- With a game running, the launcher shows Resume and Close game. **(proposal)**
- Closing a game always asks first, warning about unsaved progress. The app asks the game to close;
  after 10 s without a response, it offers to force it. **(proposal)**
- Opening another game while one is running asks whether to close the first. **(proposal)**
- The low battery warning shows in the launcher and when opening a game, not over it. **(proposal)**
- The launcher ignores all other input while the game is in front.

**Opening a game:** the art grows until it fills the screen and stays until the game window appears.
If nothing appears in 60 s, a message offers to open Steam's Big Picture, which works with the
controller, to solve a sign-in, an update or a cloud conflict. **(proposal)**

**Choose games:** a grid.
- Shows the covers of everything found: Steam games and Start menu shortcuts. A turns a cover on or
  off, and only those that are on show on the main screen. LB and RB switch between All, Steam and
  PC programs. Changes are saved at once.
- Opens on the first run on the TV and later from Settings, Games. **(proposal)**
- On the first run, Steam games start on and programs start off. A new Steam game starts on. Steam
  components that are not games and uninstallers are not listed. **(proposal)**

**Games without a store (proposal)**
- They come from the Start menu. Anything missing there can be added as a shortcut (`.lnk` or
  `.url`) in `%APPDATA%\tv-launcher\games`. A lone `.exe` does not work, as it needs its neighboring
  files.
- **Cover:** an image with the same name in the `art` folder; otherwise SteamGridDB, if the user
  puts their key in the settings file; otherwise a card with the icon and the name.
- An image named after the game id in the `art` folder also replaces a Steam cover.

**Hours and last session:** read from Steam's local files for its games (confirm on the PC), and
measured by the agent for the others.

**Several controllers:** any of them navigates. The corner shows the battery of the last one used
and the card lists all.

**No games chosen:** the screen offers to open Choose games. **(proposal)**

**No controller:** only the corner icon changes, dimmed and crossed out. No screen or message gets
in the way, and the keyboard keeps working.

**Language:** English by default; Settings switches to Portuguese at once, without a restart. Game
names are never translated.

## Main screen: Showcase

- **Selected game:** a large cover in the center. Below it, the name and a line such as "22 h played
  · yesterday".
- **Neighbors:** up to 4 on each side, turned in depth, smaller and darker.
- **Background:** the selected game's art, blurred and darkened, changing smoothly. The cover's main
  color tints the background and the glow behind it. Bright art is darkened more, so white text
  stays readable. **(proposal)**
- **Corners:** clock on the left and controller battery on the right.
- **Loop:** with 3 or more games the row wraps around, so the selected game always has neighbors on
  both sides. With 2, the other one sits beside it. **(proposal)**
- **Button hints:** a discreet line at the bottom shows after a few idle seconds and hides on
  navigation. It uses the icons of the controller in use. **(proposal)**

Prototype measurements, in % of the screen width; `d` is the distance from the selected game:

| Item | Selected | Neighbor |
|---|---|---|
| Size | 23 x 34.5 | scale 0.86 - 0.05 d |
| Horizontal position | 0 | 13 + 9.5 d |
| Rotation | 0 | 48 degrees, facing the center |
| Brightness | 100% | 62% - 8% per step |

Covers sit 3 above the vertical center, with 0.9 corners, a perspective distance of 95 and a 380 ms
movement with the curve `cubic-bezier(0.32, 0.72, 0, 1)`.

## Settings: Columns

Categories on the left and options on the right, over the blurred art. Up and down go through the
options and move to the next category at the end of a list; left and right change the value, saved
at once. The first value is the default unless noted.

- **Display**
  - Open automatically on the TV: on, off
  - Known displays: a list to switch each one between monitor and TV
  - Delay before opening: none, 5 s (default), 10 s
  - Best resolution and refresh rate: on, off
  - HDR: on, off
- **Games**
  - Steam: on, off
  - Choose games: opens the grid
  - Sort by: last played, A to Z, most played
- **Controller**
  - Hold the Xbox button: back to the launcher, close game, do nothing
  - Button icons: automatic, Xbox, PlayStation
  - Low battery warning: at 20%, at 10%, never
- **Appearance**
  - Language: English, Português
  - Animations: full, reduced
  - Text size: normal, large
  - Sounds: off, on
- **System**
  - Audio when opening: switch to the TV, leave as is
  - Start with Windows: on, off
  - Minimize when the mouse moves: on, off

## Controller stats: Discreet

- **Always visible:** only the icon and the battery, in the top right corner.
- **Card:** the View button opens a card in the same corner, over the dimmed screen.
- **Several controllers:** the card repeats the block for each one.
- **Card content:** controller name, connection, battery bar and value, estimated time left, stick
  drift and session time.

What Windows lets the app read:

| Data | Xbox | DualSense |
|---|---|---|
| Battery | 4 levels for sure; % to be tested | 10% steps |
| Charging | To be tested | Yes |
| Wired or wireless | Yes | Yes |
| Bluetooth or USB adapter | To be tested | To be tested |
| Drift and triggers | Yes | Yes |
| Time left | Learned estimate | Learned estimate |

- **Percentage:** if Windows only gives 4 levels, show the level and do not make up a number.
- **Xbox button:** it can be read, but Windows also opens Game Bar and, when held, Task View. It
  cannot be the only way back, hence Menu + View.

## Approaches for the interface

- **Slint 1.19 with wgpu (chosen):** native, a single process. Slint has no 3D perspective, which
  Showcase needs, so the carousel is drawn in wgpu (a few covers with perspective and rounded
  corners) and Slint handles text, the controller card, the grid and settings. The integration is
  official but marked unstable (`unstable-wgpu-30`): pin `~1.19`. Free with attribution, or GPLv3.
- **Tauri 2:** the screen would be HTML and CSS, with perspective built in and less custom code. It
  uses WebView2, with several processes, more memory and a slower start. There are reports of the
  controller going silent because of focus.
- **Bevy:** real 3D, but it is a game engine that draws nonstop by default. Too heavy here.

## Architecture

Two executables in the same workspace:

- **Agent:** a light process started with Windows (the user's Run key). It watches the displays,
  opens and closes the interface and follows the running game.
- **Interface:** fullscreen. It closes or stays idle while a game runs and returns on the same game.

| Part | Responsibility | How |
|---|---|---|
| Displays | Recognize the TV | `QueryDisplayConfig`, by EDID or path |
| Library | List installed games | Steam and Start menu, same interface |
| Art | Cover, background, logo, color | Local cache, resized and blurred ahead |
| Controller | Input and battery | SDL 3.4 and Windows.Gaming.Input |
| Execution | Open and detect the end | Processes in the game's folder |
| Settings | Read and save options | A file in `%APPDATA%` |

**Detecting the TV**
- The agent stores the identity of each display. "It is HDMI" is not enough.
- It queries the displays when it starts, as sign-in may bring no event. Then it reacts to
  `WM_DISPLAYCHANGE` (hidden top-level window) and to the monitor notification, after a short wait.

**Games**
- **Steam:** `libraryfolders.vdf` and `appmanifest_*.acf`; opens through `steam://rungameid/<id>`.
  Art comes from `appcache/librarycache`, whose layout varies.
- **Without a store:** the agent starts the shortcut's target and watches that target's folder.
- **SteamGridDB:** check the terms of use before integrating it.

**End of a game:** watch the processes of the install folder, tolerating games that restart
themselves. The Steam registry only confirms, as it can lag.

## Tests on the real PC

To be settled before the plan, in this order:

1. **TV off but plugged in over HDMI:** does Windows still see it? Also check standby, another input
   and sign-in. If it looks connected, the opening rule has to change.
2. **Returning to the launcher** after closing Steam games and others; Windows limits which program
   can come to the front.
3. **The real controller** on each connection: battery, connection and Xbox button.
4. **Steam running:** duplicated input, or commands reaching the launcher during a game.
5. **Showcase in 4K** at 60 and 120 fps: the wgpu carousel inside a Slint window.
6. **Connecting and disconnecting the controller** with SDL next to a Slint window.
7. **Games with their own launcher or anti-cheat:** detecting the end.
8. **Steam files** on this installation: art folder, hours played and last session.
9. **HDR, refresh rate and sound:** change and undo, including after killing the app.

## Feasibility of the extras

- **Sound on the TV:** possible through an undocumented API; a Windows update may break it.
- **HDR and 120 Hz:** possible; HDR is poorly documented.
- **Sleep and shut down:** possible through Windows APIs.

## Left to the builder

Module names, the settings file format, exact animation times and smaller libraries.
