# TV Launcher: design

**Status:** approved by the user on 2026-12-24, together with the prototype. How it opens, the
languages and some behaviors changed on 2026-12-25, games without a store on 2026-12-26, and
battery, art and search on 2026-12-28, after the first checks on the PC. The changes are listed in
`docs/decisions.md` and the measurements in `docs/windows-checks.md`.

Items marked **(proposal)** were decided by the author and approved along with the design. Those
marked **(to confirm)** came later and the user has not confirmed them. The
interactive prototype with every screen is `docs/mockups/prototype.html`. If it and this text
disagree, the prototype wins on looks and this text wins on behavior.

## Goal

When the PC is on the TV, a launcher opens fullscreen by itself and the user picks a game with the
gamepad. On the desk monitor, nothing shows unless the user taps the Xbox button. It replaces
Playnite, which does far more than needed.

**What the user asked for**
- A very modern design that works with 2 or 3 games and with many.
- The selected game highlighted in the center, with its neighbors visible.
- Stats of the connected controller.
- A settings page.
- An interactive screen to choose the games.
- Objective, clean and only what is needed.
- Simpler and more efficient than Playnite, preferably in Rust, for Windows.
- English, Portuguese and Spanish, following the system language.

**Out of scope:** plugins, themes, metadata editing, a store, the mouse as a main input, other
operating systems.

**It fails if it:** opens by itself on the desk monitor, needs a keyboard on the couch, weighs on a
running game, or leaves the user stuck outside the launcher after closing a game.

## Context from the user

- **Games:** Steam and games without a store. No Epic, GOG, Xbox or emulators.
- **Displays:** the monitor and the TV are never on together. The TV is not OLED.
- **Controller:** a GameSir pad that Windows sees as a wired Xbox 360 controller, very probably
  through its 2.4 GHz adapter. It reports no battery. The app must work with Xbox and PlayStation.
- **TV:** 4K at up to 60 Hz, with HDR, according to the data Windows keeps about it.

## Features of the first version

| Group | Features |
|---|---|
| Open and close | Xbox button; by itself on chosen displays; last game first; return after a game |
| Open and close | Sleep or shut down from the controller; make way for the mouse |
| Games | Automatic covers; hide; choose games; hours and last session |
| Controller | Battery and connection; Xbox button in a game; several controllers |
| TV and sound | Sound on the TV; best resolution and refresh rate; HDR; navigation sounds |
| Look | Ambient color from the cover; transition when opening a game; clock |
| Language | English, Portuguese and Spanish |

**Declined:** favorites, jump by letter, random game, video apps, outdated game warning, controller
test page, vibration while navigating, screen saver, video on the selected game.

## Behavior

**Known displays:** every display that is connected is added to a list in Settings, without asking
anything. Each one has "Open by itself on this display", off for new displays. With it on, the
launcher opens by itself when that display connects. Virtual displays, such as those of streaming
programs, are listed too, but picture and sound are never changed on them, as the streaming program
takes care of both.

**First use:** the first time the launcher opens, it shows Choose games.

**Tap on the Xbox button.** It works on any display, including the desk monitor:

| Situation | What the tap does |
|---|---|
| Launcher closed or minimized | Opens it or brings it back |
| Another screen of the launcher | Goes to the main screen |
| Main screen | Nothing |
| In a game opened by the launcher | Shows Resume and Close game |
| On that menu | Goes back to the game |
| A game is opening or closing | Nothing |
| Big Picture is open | Nothing; Steam uses the button |
| Another program is in full screen | Nothing |
| The tap that turns the controller on | Nothing |
| PC asleep, off or at sign-in | Nothing |

- **Menu + View for 1 s** is the backup. It opens or returns to the launcher in the same cases, and
  also from Big Picture and over another program in full screen.
- **Holding the Xbox button** is not used: Windows uses it for Task View.
- **Setup on the PC:** Windows must stop opening Game Bar with the controller, and Steam may need
  its own Xbox button option off. This is done once, with the user. **(proposal)**

**TV session**
- **Applies** to displays where the launcher opens by itself. On the others, the tap just opens the
  launcher, and only the picture that the user chose for that display changes, if there is one. See
  `2026-12-30-picture-of-each-display-design.md`.
- **Starts** when such a display becomes active, after the chosen delay, or when the launcher is
  opened on it. It opens on the last played game. The agent saves the current state, moves the sound
  to the TV, picks the highest refresh rate at the native resolution and turns HDR on. On the
  user's TV that is 4K at 60 Hz.
- **Continues** during a game, while the launcher is minimized, and even if the interface closes to
  free memory. Nothing is undone in those cases.
- **Ends** with Exit or when the TV is no longer active. The launcher closes; a running game is left
  alone. When the TV goes away, the launcher minimizes at once and the session ends after 10 s, as
  the TV may only have blinked. If it is back before that, the best mode is applied again and the
  launcher returns only if it was in front. After Exit, a blink opens nothing either. A tap while the
  TV is gone ends its session and shows the launcher on the display that is left.
- **Changes by hand** win: if the user moved the sound away from the TV, or turned HDR off, it stays
  that way.
- **A game that was already open** when the TV connects is left alone: only the sound moves, and the
  rest waits until it ends.
- **Undoing:** the sound goes back at once. Resolution, refresh rate and HDR are saved per display
  and can only be undone while it is active: at once with Exit, or the next time the TV is back if
  it was turned off. The state is kept on disk, to survive a crash. What does not work at once, such
  as the sound of a headset that is not ready yet, is tried again for a minute.
- **Settings file with an error:** it is kept as `settings.broken`, the original settings are used,
  and a notice says so until the user presses a button that is not a direction.
- A failure in sound, refresh rate or HDR does not stop the launcher from opening.
- **Reopening:** after Exit, a tap on the Xbox button. The Start menu shortcut also opens it by hand
  on any display. **(proposal)**

**Mouse:** real movement, above a small threshold, minimizes the launcher; any controller button
brings it back, except over another program in full screen, which may be using the controller. It
applies on every display, but never during a game, while Big Picture is open or while the
controller is in use, as Steam may move the pointer with its sticks. Whoever opens or restores the
launcher with the mouse can move it: it only counts after the controller is used.

**Closing the window** from Windows, such as from the taskbar or with Alt+F4, is the same as Exit.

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
- A tap on the Xbox button, or Menu + View for 1 s, goes back to the launcher.
- With a game running, the launcher shows Resume and Close game. **(proposal)**
- Closing a game always asks first, warning about unsaved progress. The app asks the game to close.
  If it is still there after 10 s, the message depends on the game:
  - It does not answer Windows: Keep waiting or Force close.
  - It answers, so it may be asking something in its own picture: Keep waiting, See the game or
    Force close.
- If Windows does not allow ending the game, the launcher says so and offers to see it.
- If the game answers with its own question, the launcher brings the game to the front instead of
  covering it, and the 10 s no longer count.
- Sleep and Shut down ask for confirmation when a game is running or opening, warning about unsaved
  progress. Otherwise they act at once.
- Opening another game while one is running asks whether to close the first. If the first asks
  something and is still open a minute later, the other one no longer opens. **(proposal)**
- The low battery warning shows in the launcher and when opening a game, not over it. **(proposal)**
- The launcher ignores all other input while the game is in front.

**Opening a game:** the art grows until it fills the screen and stays until the game window appears.
If nothing appears in 60 s, a message offers to open Steam's Big Picture, which works with the
controller, to solve a sign-in, an update or a cloud conflict. **(proposal)**
- **B while it opens** goes to the main screen, where the game shows "Opening…". The game still
  takes the screen when its window appears. A on that game shows the opening screen again.
- **Another game** cannot be opened meanwhile: a message offers to see the one that is opening.
- **After 60 s** the message also shows if the user is on another screen, and the game no longer
  shows as opening. If its window appears later, it still takes the screen.
- **Windows of Steam** stay under the opening screen. One that is in front for 10 s may be asking
  something, so the opening screen stops covering it.
- **In Big Picture,** only Menu + View for 1 s returns to the launcher; no other button does.

**Choose games:** a grid.
- Shows the covers of everything found: Steam games and programs on the PC. A turns a cover on or
  off, and only those that are on show on the main screen. LB and RB switch between All, Steam and
  PC programs. Changes are saved at once.
- Opens on the first use and later from Settings, Games. **(proposal)**
- On the first run, Steam games start on and programs start off. A new Steam game starts on. Steam
  components that are not games and uninstallers are not listed. **(proposal)**

**Finding games without a store**
- **Search:** Y in Choose games looks in the Start menu, the installed programs and the game folders
  of each drive. B cancels. New finds come first, with a "New" tag and turned off. The same search
  runs by itself on the first use, where nothing gets the tag. **(to confirm)**
- **Game folders:** folders such as `Games` or `Jogos` at the top of a drive. **(to confirm)** They
  come before the Start menu, as the user's games have no shortcut. In each game's folder, the
  largest program is the game, ignoring installers, uninstallers and anti-cheat.
- **Add game:** X in Choose games opens the drives, then folders, then the program. Uninstallers are
  labeled and cannot be added. The recognized name shows before adding, and the cover too in the
  folders of games. Elsewhere it is only looked for after adding, as the names of the other programs
  are private. The game starts on.

**Name and images of games without a store**
- Both are automatic; the user never types a name. The Steam store is searched first and needs no
  key. SteamGridDB is optional and only used for games Steam does not have.
- **Key:** only for SteamGridDB. Each user creates a free one and it stays in the settings file on
  that PC. It is never in the program or in this repository. Without it, SteamGridDB is skipped.
- **Finding the name:** try the shortcut's name, the program's product name, the folder and the
  file name. Clean each one (joined words, symbols, accents, Roman numerals) and accept only a
  result with exactly the same cleaned name, so a wrong game is not shown.
- **No match or no internet:** the name found on the PC, on a card with the icon.
- An image in the `art` folder, named after the game id, replaces any cover, including Steam's.

**Hours and last session:** for Steam games, the hours come from `localconfig.vdf` and the date from
the newer of that file and the appmanifest, as the first can lag by days. For the others, the agent
measures both.

**Several controllers:** any of them navigates. The corner shows the battery of the last one used
and the card lists all.

**No games chosen:** the screen offers to open Choose games. **(proposal)**

**No controller:** only the corner icon changes, dimmed and crossed out. No screen or message gets
in the way, and the keyboard keeps working.

**Language:** the Windows display language by default: English, Portuguese or Spanish, in any
regional variant. With any other language, English. Settings can fix one of the three, at once and
without a restart. Game names are never translated.

## Main screen: Showcase

- **Selected game:** a large cover in the center. Below it, the name and a line such as "22 h played
  · yesterday".
- **Neighbors:** up to 4 on each side, turned in depth, smaller and darker.
- **Background:** the selected game's art, blurred and darkened, changing smoothly. The cover's main
  color tints the background and the glow behind it. Bright art is darkened more, so white text
  stays readable. **(proposal)**
- **Corners:** clock on the left, with the specs of the PC next to it, and controller battery on the
  right.
- **Loop:** with 3 or more games the row wraps around, so the selected game always has neighbors on
  both sides. With 2, the other one sits beside it. **(proposal)**
- **Button hints:** a discreet line at the bottom, always there. It uses the icons of the controller
  in use.

Prototype measurements, in % of the screen width; `d` is the distance from the selected game:

| Item | Selected | Neighbor |
|---|---|---|
| Size | 23 x 34.5 | scale 0.86 - 0.05 d |
| Horizontal position | 0 | 13 + 9.5 d |
| Rotation | 0 | 48 degrees, facing the center |
| Brightness | 100% | 62% - 8% per step |

Covers sit 3 above the vertical center, with 0.9 corners, a perspective distance of 95 and a 380 ms
movement with the curve `cubic-bezier(0.32, 0.72, 0, 1)`.

## Settings: Tabs

Categories as tabs at the top and options under them, over the blurred art. LB and RB change the
category, and so do left and right on the tabs, which are above the first option. Up and down go
through the options; left and right change the value, saved at once. The first value is the default unless noted.

- **Display**
  - Known displays: a list, where each one opens its page: resolution, refresh rate, HDR and
    whether the launcher opens by itself on it, off by default
  - Delay before opening: none, 5 s (default), 10 s
- **Games**
  - Steam: on, off
  - Choose games: opens the grid
  - Sort by: last played, A to Z, most played
- **Controller**
  - Button icons: automatic, Xbox, PlayStation
  - Low battery warning: at 20%, at 10%, never. A controller that only reports a level warns at the
    lowest one, unless set to never. One that reports nothing never warns, and the row only shows
    while a controller that reports its battery is connected
- **Appearance**
  - Language: same as Windows, English, Português, Español
  - Animations: full, reduced
  - Text size: normal, large
  - Sounds: off, on
- **System**
  - Audio when opening: switch to the TV, leave as is
  - Start with Windows: on, off
  - Minimize when the mouse moves: on, off

## Controller stats: Discreet

- **Always visible:** only the icon and, when known, the battery, in the top right corner.
- **Card:** the View button opens a card in the same corner, over the dimmed screen.
- **Several controllers:** the card repeats the block for each one.
- **Card content:** controller name, connection, battery bar and level, stick drift and session
  time. What is not known is left out. The time left is not shown, as Windows gives only four levels.

What Windows lets the app read:

| Data | Xbox | DualSense |
|---|---|---|
| Battery | 4 levels for sure; % to be tested | 10% steps |
| Charging | To be tested | Yes |
| Wired or wireless | Yes | Yes |
| Bluetooth or USB adapter | To be tested | To be tested |
| Drift and triggers | Yes | Yes |
| Time left | Learned estimate | Learned estimate |

- **Without a percentage:** if Windows only gives 4 levels, the corner shows four bars and the card
  shows the bars and a word: High, Medium, Low or Almost empty. No number is made up, and time left
  is hidden until it has been learned.
- **Without battery information:** the corner shows only the icon. The card shows the name, stick
  drift and session time, and hides battery, time left, connection and charging. XInput reports
  such a controller as "wired, full", and that must be read as "unknown", never as 100%.
- **Input:** read through XInput for Xbox controllers, since it works in the background. A DualShock
  4 or DualSense, real or made by a streaming program, is read from its own reports.
  Windows.Gaming.Input gave no fresh data without focus.
- **Xbox button:** the tap is read through an undocumented call, and Windows also opens Game Bar
  unless that is turned off. It cannot be the only way, hence Menu + View. The call answers on the
  user's PC, but the button itself was not tested.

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

- **Agent:** `tv-launcher.exe`, a light process started with Windows (the user's Run key).
  `tv-agent.exe` is the same with a console and commands. It watches the displays and
  the controller, even with the interface closed, opens and closes the interface and follows the
  running game.
- **Interface:** fullscreen. It closes or stays idle while a game runs and returns on the same game.

| Part | Responsibility | How |
|---|---|---|
| Displays | Recognize the TV | `QueryDisplayConfig`, by EDID or path |
| Library | List installed games | Steam, PC search and added games, same interface |
| Art | Cover, background, logo, color | Steam files, SteamGridDB, local cache |
| Controller | Input and battery | SDL 3.4 and Windows.Gaming.Input |
| Execution | Open and detect the end | Processes in the game's folder |
| Settings | Read and save options | A file in `%APPDATA%` |

**Detecting the TV**
- The agent stores the identity of each display. "It is HDMI" is not enough.
- It queries the displays when it starts, as sign-in may bring no event. Then it reacts to
  `WM_DISPLAYCHANGE` (hidden top-level window) and to the monitor notification, after a short wait.

**Games**
- **Steam:** `libraryfolders.vdf` and `appmanifest_*.acf`; opens through `steam://rungameid/<id>`.
  The local art is only 300x450 and 1920x620, so the 600x900 and 3840x1240 files are downloaded once
  and cached. `appcache/librarycache`, whose layout varies, is used without internet.
- **Without a store:** the agent starts the shortcut's target or the added program, in its own
  folder, and watches that folder.
- **SteamGridDB:** API v2 with the user's key. Each game is asked for once and its images are kept
  on the PC, already resized and blurred. Terms are in `docs/research.md`.

**End of a game:** watch the processes of the install folder, tolerating games that restart
themselves. The Steam registry only confirms, as it can lag.

## Tests on the real PC

To be settled before the plan. `docs/windows-checks.md` has the steps for these and for every other
feature, with what to do if one fails:

1. **TV off but plugged in over HDMI:** does Windows still see it? Also check standby, another input
   and sign-in. If it looks connected, the automatic start is unreliable and the
   Xbox button is the way to open.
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
