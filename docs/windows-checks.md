# Windows checks before implementation

Checks that decide whether the design and the mockup can be built on the user's PC. A Claude Code
session on that PC runs them together with the user. Written on 2026-12-25.

**No snippet, command or probe described here has been run.** Outcomes come from documentation and
source code. *[third party]* means only other projects or users report it; *[unverified]* means no
source was found. Facts without a link are sourced in `docs/research.md`.

## Planned features and expected feasibility

| Feature | Expected | Checks | Main doubt |
|---|---|---|---|
| Tap on Xbox opens the launcher | Uncertain | B7, D2 | Undocumented call; Game Bar and Steam use it |
| Start by itself on chosen displays | Uncertain | C1, C2, C3 | A TV that is off may still look connected |
| Start with Windows | Likely | A7, C3 | Start time; a PIN needs a keyboard |
| Return after a game closes | Uncertain | D2, D3 | Windows limits who takes the foreground |
| Menu + View for 1 s | Likely | B8, D2 | The game receives the presses too |
| Battery as a % on Xbox | Unlikely | B2 | Four levels; SDL turns them into fake numbers |
| Battery as a % on DualSense | Likely, 10% steps | B2 | An exact value such as 82% is not possible |
| Low battery at 20% or 10% | Unlikely on Xbox | B4 | Both values fall in the same level |
| Charging, connection type | Uncertain | B3 | USB may hide the battery; no direct API |
| Time left | Uncertain | B4 | Needs hours of data per controller |
| Name, icons, stick drift | Likely | B1, B5 | Generic names |
| Several controllers | Likely | B6, B10 | The same controller listed twice |
| Controller while Steam runs | Uncertain | B9 | Duplicates; sticks that move the mouse |
| Make way for the mouse | Uncertain | B11 | False movement; coming back |
| Steam library | Likely | A2, D8 | Games that are not ready to play |
| Covers and art as drawn at 4K | Unlikely | A3, E2 | The usual files are 300x450 and 1920x620 |
| Hours and last session | Likely | A4 | Undocumented file, written late |
| Search for games on the PC | Uncertain | A5, D9 | Too many tools; Store apps have no shortcut |
| Name and art without a store | Likely | A6 | Short file names; needs a key |
| Launch and detect the window | Uncertain | D1, D8 | Game launchers and Steam dialogs |
| Close a game, force it | Uncertain | D5, D6 | Hidden dialogs; protected processes |
| Games as administrator | Unlikely | D7 | Windows blocks control from a normal app |
| Big Picture as a way out | Uncertain | D8 | Coming back at the right time |
| Best resolution and refresh rate | Likely | C4, C7 | Cable, port and TV limits |
| HDR | Likely | C5, C7 | Look of the interface with HDR on |
| Sound on the TV | Uncertain | C6, C7 | Undocumented API; matching output to TV |
| Showcase at 4K, 60 or 120 | Likely | E1 | Unstable integration in Slint |
| Transition, blur, ambient color | Uncertain | E2 | Art resolution |
| Text, Portuguese, settings | Likely | E3, E4 | Overscan; size at a distance |
| Light on a running game | Likely | E5 | Memory; time to come back |
| Sleep and shut down | Uncertain | F1, F2, F3 | Modern Standby; waking the PC |
| Install and run unsigned | Uncertain | A1, F4 | Smart App Control blocks unsigned code |

## Known without testing

These come from reading the design and the mockup. Ask the user about them; none needs Windows.

1. **Art is too small for 4K.** The selected cover is 23% of the width: 883x1325 pixels at 4K. Three
   covers and three backgrounds used by the mockup were measured on 2026-12-25: all covers are
   300x450 and all backgrounds 1920x620. A `_2x` version was found for one game (600x900 and
   3840x1240). Steam keeps local copies at 300x450 for many games *[[third
   party](https://github.com/sherlock-kernel/SherlockOS/pull/857)]*.
2. **"No controller" card.** The View button opens it, so without a controller only a keyboard can.
   "Press its center button to connect" is not seen by the person who needs it.
3. **Display names.** Known displays shows the model names Windows gives. Two equal displays have
   the same name, and no screen lets the user rename one.
4. **SteamGridDB key.** Name, cover, background and logo of games without a store need a free
   personal key. No screen asks for it yet, and typing it with a controller is slow.
5. **Any button brings it back.** While the user controls a program with the controller, the first
   press would bring the minimized launcher back.
6. **Triggers** are in the design's table of data but not on the card.
7. **The 60 s message** always blames Steam, including for games without a store.
8. **Large text** changes neither the Choose games screen nor the name on a cover without art.
9. **Epic, GOG and Xbox games are out of scope**, but Minecraft in the mockup may be a Store app,
   which has no shortcut file (A5).

## How to run

**Order.** Sessions are grouped by what the user must have at hand. Checks that can change the
design come first in each one. With little time, run A1, B7, C2, B2, B9, D2, D3 and A3 first.

| Session | At hand | Checks |
|---|---|---|
| A. The PC alone | PC on the monitor | A1 to A7 |
| B. Controllers | PC on the monitor, every controller, cable, adapter | B1 to B11 |
| C. The TV | PC on the TV, TV remote, keyboard, mouse | C1 to C9 |
| D. Games | Same as C, one controller, installed games | D1 to D11 |
| E. The look | Same as C, one controller, seen from the couch | E1 to E6 |
| F. Power and install | Same as C | F1 to F5 |

**Labels**
- **Blocking:** without it, the core of the app does not work. Solve it before the plan.
- **Changes the UI:** a screen, option or text changes, but the app still works.
- **Nice to know:** affects how it is built or a detail.

**Rules**
- **Read-only by default.** A step marked **CHANGES THE SYSTEM** comes with its undo. Ask the user
  before running it and confirm the undo afterwards.
- **Windows PowerShell 5.1** (`powershell.exe`) for the snippets; some do not work in version 7.
- **Keep logs local**, in `%TEMP%\tv-checks`. This repository is public: results must not include
  user names, Steam ids, serial numbers, network names or full personal paths.
- **Anti-cheat:** stay in the main menu, never in an online match. Do not inject code, read memory
  or open the game with more than `PROCESS_QUERY_LIMITED_INFORMATION`. Skip D5 and D6 for those
  games except where stated.
- **The user acts, Claude reads the log.** Say exactly what to press and when. Every probe writes
  the time of each event, so nobody has to watch the screen.

**Probes.** Small throwaway Rust programs, kept outside the repository and deleted at the end. They
need the Rust toolchain and the Visual Studio C++ build tools; ask before installing them. Do A1
first, as it says whether they can run. Crate versions checked on 2026-12-25.

| Probe | Does | Crates |
|---|---|---|
| `pad` | Logs controllers, battery, buttons, sticks | `sdl3` 0.24, `windows` 0.101 |
| `agent` | Logs displays, processes, foreground; changes and undoes | `windows` 0.101 |
| `stage` | Fullscreen Slint window with the carousel | `slint` ~1.19 with `unstable-wgpu-30` |
| `dummy` | Fake game with switches, listed below | `windows` 0.101 |

- `sdl3` 0.24 depends on `sdl3-sys` 0.7, which carries SDL 3.4. Log `SDL_GetVersion` to be sure.
- `dummy` switches: `--ignore-close`, `--confirm-close`, `--hang`, `--respawn`, `--slow 70`. It
  replaces a real game wherever a real one would risk saved progress.

## Session A: the PC alone

### A1. Windows version and permission to run unsigned programs
**Blocking · Uncertain**
- **Proves:** the launcher, and the probes, can run. Smart App Control blocks unknown unsigned code
  ([docs](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview)). Also
  records the facts used by other checks. Used by: everything.
- **Run:**
  ```powershell
  Get-ComputerInfo OsName, OsDisplayVersion, OsBuildNumber
  Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion
  (Get-MpComputerStatus).SmartAppControlState   # property name unverified
  powercfg /a
  ```
  Confirm in Windows Security, App and browser control, Smart App Control settings.
- **User:** nothing.
- **Pass:** Smart App Control is off, and a "hello world" built on the PC opens.
- **If it fails:** the user decides between turning it off and signing the program with a trusted
  certificate. The documentation says turning it off in Settings cannot be reversed there. In
  evaluation mode it may turn on later, so treat it as a fail.

### A2. Steam library
**Blocking · Likely**
- **Proves:** installed games can be listed, and those updating or broken told apart. Used by: main
  screen, Choose games, Settings: Steam.
- **Run:**
  ```powershell
  $steam = (Get-ItemProperty HKCU:\Software\Valve\Steam).SteamPath
  $vdf = Get-Content "$steam\steamapps\libraryfolders.vdf" -Raw
  [regex]::Matches($vdf, '"path"\s+"([^"]+)"') | ForEach-Object {
    $dir = $_.Groups[1].Value -replace '\\\\', '\'
    Get-ChildItem "$dir\steamapps\appmanifest_*.acf" | ForEach-Object {
      $t = Get-Content $_.FullName -Raw
      '{0} | state={1} | {2}' -f [regex]::Match($t, '"appid"\s+"(\d+)"').Groups[1].Value,
        [regex]::Match($t, '"StateFlags"\s+"(\d+)"').Groups[1].Value,
        [regex]::Match($t, '"name"\s+"([^"]*)"').Groups[1].Value
    }
  }
  ```
  Repeat with `steamlocate` 2.1 and compare. Repeat while a game updates and after uninstalling one.
- **User:** compare the list with Steam; pause a game update halfway; uninstall any small game.
- **Pass:** every installed game appears once. State 4 means ready *[third party]*. The update shows
  another value. Redistributables (228980) and tools can be filtered by id or name.
- **If it fails:** read the files directly instead of the crate. If states are unclear, list the
  game anyway and let the 60 s message handle it. Tools that slip in start off in Choose games.

### A3. Steam cover, background and logo files
**Changes the UI · Unlikely as drawn**
- **Proves:** each game has a cover, a background and a logo on disk, large enough for 4K. Used by:
  main screen, Choose games, Opening a game, Closing.
- **Run:**
  ```powershell
  Add-Type -AssemblyName System.Drawing
  $cache = (Get-ItemProperty HKCU:\Software\Valve\Steam).SteamPath + '\appcache\librarycache'
  Get-ChildItem $cache -Recurse -File |
    Where-Object Name -match '(library_600x900|library_capsule|library_hero|logo).*\.(jpg|png)$' |
    ForEach-Object {
      $i = [Drawing.Image]::FromFile($_.FullName)
      '{0} | {1}x{2}' -f $_.FullName.Substring($cache.Length), $i.Width, $i.Height
      $i.Dispose()
    }
  ```
- **User:** nothing. If files are missing, open that game's page in Steam and run it again.
- **Pass:** every installed game has the three files; the cover is at least 883 pixels wide and the
  background at least 2160 high for a sharp result at 4K. Expect 300x450 and 1920x620.
- **If it fails:** in order: use a local `_2x` file; download it from Steam's servers, whose
  addresses `IStoreBrowseService/GetItems` lists without a key (see `docs/research.md`); accept the
  blur after seeing E2; make the selected cover smaller; use SteamGridDB. Without a logo, show the
  name, as the mockup does. Look in both `<appid>\` and `<appid>\*\`.

### A4. Hours and last session of Steam games
**Changes the UI · Likely**
- **Proves:** "22 h played · yesterday" and two Sort by options work for Steam games. Used by: main
  screen, Settings: Sort by, the game shown first.
- **Run:** read `userdata\<account>\config\localconfig.vdf`, under `Software\Valve\Steam\apps`:
  `Playtime` in minutes and `LastPlayed` in Unix time *[[third
  party](https://github.com/aesxsc/steam-game-list-exporter/issues/1)]*. Upper and lower case vary.
  The file has private data: print only these fields.
  ```powershell
  $steam = (Get-ItemProperty HKCU:\Software\Valve\Steam).SteamPath
  Get-ChildItem "$steam\userdata\*\config\localconfig.vdf" | ForEach-Object {
    "account file, saved $($_.LastWriteTime)"
    switch -Regex -File $_.FullName {
      '^\s*"(\d+)"\s*$' { $id = $Matches[1] }
      '^\s*"(LastPlayed|Playtime)"\s+"(\d+)"' { "$id $($Matches[1])=$($Matches[2])" }
    }
  }
  ```
- **User:** compare three games with Steam. Later, in D3, note when the file changes after a game.
- **Pass:** values match Steam, and the update arrives within a minute after the game closes.
- **If it fails:** use `LastPlayed` from `appmanifest_*.acf` for the date *[unverified]*, and the
  agent's own count for hours, starting at zero. If it only arrives late, the agent adds its own
  measurement until Steam catches up. With several accounts, use the most recent one in
  `config\loginusers.vdf`.

### A5. Search for games on the PC
**Changes the UI · Uncertain**
- **Proves:** games without a store can be found, without a list full of tools. Used by: Choose
  games: PC programs, Searching for games, New games found, Add game.
- **Run:** `CreateShortcut` only reads an existing file here; nothing is saved.
  ```powershell
  $sh = New-Object -ComObject WScript.Shell
  $dirs = "$env:ProgramData\Microsoft\Windows\Start Menu", "$env:APPDATA\Microsoft\Windows\Start Menu"
  Get-ChildItem $dirs -Recurse -Include *.lnk, *.url | ForEach-Object {
    $s = $sh.CreateShortcut($_.FullName)
    '{0} | {1} | {2}' -f $_.BaseName, $s.TargetPath, $s.Arguments
  }
  # Also shows Store apps
  Get-StartApps | Sort-Object Name | ForEach-Object { '{0} | {1}' -f $_.Name, $_.AppID }
  $un = 'Microsoft\Windows\CurrentVersion\Uninstall\*'
  $roots = 'HKLM:\Software', 'HKLM:\Software\WOW6432Node', 'HKCU:\Software'
  Get-ItemProperty ($roots | ForEach-Object { "$_\$un" }) -EA 0 |
    Where-Object DisplayName | Sort-Object DisplayName |
    ForEach-Object { '{0} | {1}' -f $_.DisplayName, $_.InstallLocation }
  Get-PSDrive -PSProvider FileSystem | ForEach-Object {
    Get-ChildItem "$($_.Root)Games", "$($_.Root)Jogos" -Directory -EA 0 | ForEach-Object FullName
  }
  ```
- **User:** mark which entries are games; name any game without a store that is missing.
- **Pass:** every such game appears; after removing uninstallers, help files, web links, system
  tools and `steam://` links, about 30 entries or fewer remain.
- **If it fails:** Store apps appear only in
  [`Get-StartApps`](https://learn.microsoft.com/en-us/powershell/module/startlayout/get-startapps)
  and open through `shell:AppsFolder\<AppID>`: ask the user whether to support them. A missing game
  is added by hand with Add game. A long list puts possible games first.

### A6. Name and images of games without a store
**Changes the UI · Likely**
- **Proves:** what such a game looks like. Used by: Game without cover art, Choose games, Add game,
  Game added, Opening a game.
- **Run:** for the games marked in A5, extract the largest icon with `SHGetImageList(SHIL_JUMBO)` or
  `IShellItemImageFactory::GetImage`. Read the product name of each `.exe` with
  `(Get-Item <exe>).VersionInfo.ProductName`. Search SteamGridDB for the shortcut, product, folder
  and file names, with the matching rule in the design. Never print or save the key in the results.
- **User:** look at the icon at the size of a cover; create a SteamGridDB key and paste it on
  this PC only.
- **Pass:** the icon has 256 pixels and the card looks good. Every game marked in
  A5 gets the right name, cover, background and logo, and none gets those of another game.
- **If it fails:** keep the card with a color and the name, as drawn. For a game that
  is not found, the user puts a cover in the `art` folder.

### A7. Starting with Windows
**Blocking · Likely**
- **Proves:** the agent starts by itself at sign-in. Used by: Settings: Start with Windows.
- **Run:** **CHANGES THE SYSTEM.** Register `agent`, which logs its start time and the displays.
  ```powershell
  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  Set-ItemProperty $run -Name TvLauncherCheck -Value '"C:\path\to\agent.exe" --log'
  # Undo, after C3 and F2, without the #:
  # Remove-ItemProperty $run -Name TvLauncherCheck
  ```
- **User:** check that "Enter Xbox mode on startup" is off, in Settings, Gaming, since it opens
  another launcher; sign out and in once; then turn the entry off in Settings, Apps, Startup, and
  repeat.
- **Pass:** it starts in under 15 s without a visible window. The off state can be read, probably in
  `Explorer\StartupApproved\Run` *[unverified]*.
- **If it fails:** Windows [does not
  guarantee](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)
  how soon these programs run. Use a scheduled task at sign-in. If the entry is off in Windows, show
  the option as Off.

## Session B: controllers

Repeat B1 to B5 for each controller the user owns, on each connection: Bluetooth, USB adapter and
cable. Record the model and connection with each result.

### B1. Recognition, name and buttons
**Blocking · Likely**
- **Proves:** the controller drives the launcher and shows the right name and icons. Used by: all
  navigation, button hints, controller card, Settings: Button icons.
- **Run:** `pad` logs `SDL_GetGamepadName`, `SDL_GetGamepadType`, vendor and product ids, and every
  button and stick. Quick look without Rust:
  ```powershell
  [void][Windows.Gaming.Input.RawGameController, Windows.Gaming.Input, ContentType=WindowsRuntime]
  1..10 | ForEach-Object {
    foreach ($c in [Windows.Gaming.Input.RawGameController]::RawGameControllers) {
      $b = $c.TryGetBatteryReport()
      '{0} | wireless={1} | {2} | {3} of {4}' -f $c.DisplayName, $c.IsWireless, $b.Status,
        $b.RemainingCapacityInMilliwattHours, $b.FullChargeCapacityInMilliwattHours
    }
    Start-Sleep 1
  }
  ```
- **User:** press the buttons in the order asked, then hold the D-pad and the stick to each side.
- **Pass:** all buttons arrive, including both of Menu and View at once. The type tells Xbox from
  PlayStation.
- **If it fails:** choose the name by vendor id: "Xbox controller", "DualSense", "Controller". With
  an unknown type, Automatic uses Xbox icons and the user picks the others.

### B2. Battery level and its real precision
**Changes the UI · Unlikely as a % on Xbox, Likely on DualSense in 10% steps**
- **Proves:** whether the corner can show "82%". Used by: every screen with the corner, controller
  card, low battery.
- **Run:** `pad` logs three sources side by side every minute: XInput, Windows.Gaming.Input and
  `SDL_GetGamepadPowerInfo`. **Do not trust the SDL number alone:** with XInput it turns the four
  levels into 10, 40, 70 and 100
  ([source](https://github.com/libsdl-org/SDL/blob/release-3.4.x/src/joystick/windows/SDL_xinputjoystick.c)).
  For DualSense it adds 5 to each step of 10
  ([source](https://github.com/libsdl-org/SDL/blob/release-3.4.x/src/joystick/hidapi/SDL_hidapi_ps5.c)).
  ```powershell
  Add-Type -Namespace T -Name X -MemberDefinition '[DllImport("xinput1_4.dll")] public static extern uint XInputGetBatteryInformation(uint i, byte t, byte[] b);'
  0..3 | ForEach-Object {
    $b = New-Object byte[] 2
    $r = [T.X]::XInputGetBatteryInformation($_, 0, $b)
    "slot $_ result=$r type=$($b[0]) level=$($b[1])"   # level 0 to 3; result 1167 = none
  }
  ```
- **User:** use the controller for a few hours over some days with `pad` in the background, with
  full and almost empty batteries. Compare with the Xbox Accessories app or Windows settings.
- **Pass:** Windows.Gaming.Input gives values other than 10, 40, 70 and 100 that fall in small
  steps.
- **If it fails:** show no number, as in Battery in bars: four bars in the corner, plus High,
  Medium, Low or Almost empty on the card. For DualSense show 80%, not 85%.
- **DualSense and DualShock 4 over Bluetooth:** SDL's enhanced reports, on by default, break
  DirectInput in other programs until the controller restarts
  ([source](https://github.com/libsdl-org/SDL/blob/release-3.4.x/include/SDL3/SDL_hints.h)). Test
  the battery with `SDL_JOYSTICK_ENHANCED_REPORTS` at `0`, `auto` and `1`, and then open an older
  game. SDL reads the DualShock 4 battery only with enhanced reports.

### B3. Charging and type of connection
**Changes the UI · Uncertain**
- **Proves:** the line "Bluetooth" or "USB, charging" on the card. Used by: controller card, Two
  controllers.
- **Run:** `pad` logs `SDL_GetGamepadConnectionState`, `IsWireless`, the battery status and the
  device path from `SDL_GetGamepadPath`. SDL reports any wired XInput controller as charging, even
  one without a battery, so check it against Windows.Gaming.Input.
- **User:** plug in the cable, unplug it, then switch between Bluetooth and the adapter. If the
  controller uses AA batteries, repeat with them.
- **Pass:** wired and wireless are always right. Bluetooth and adapter have different paths.
  Charging only shows when it is charging.
- **If it fails:** write "Wireless" or "Cable" and leave charging out. Over a cable, an Xbox
  controller may give no level (XInput calls it wired, "without a battery"): show "Cable" in the
  corner and hide the bar.

### B4. Low battery warning and time left
**Changes the UI · Unlikely on Xbox**
- **Proves:** "At 20%", "At 10%" and "Time left, about 14 h". Used by: Settings: Low battery
  warning, Low battery, Low battery when opening a game, controller card.
- **Run:** use the B2 log. Mark the moment each level changes and when the controller turns off.
- **User:** use one controller until it turns off, once.
- **Pass:** the two warning values happen at different moments, and time left at the first one is
  within 30% of the real one.
- **If it fails:** with four levels, both options warn at the lowest level, as in the design. Show
  time left only after one full discharge has been seen for that controller; until then, hide the
  line. AA batteries may never give a useful value.

### B5. Stick drift, triggers and session time
**Changes the UI · Likely**
- **Proves:** "Stick drift L 1% · R 2%". Used by: controller card.
- **Run:** `pad` logs raw axes at rest for 10 s, then the triggers from released to fully pressed.
- **User:** put the controller on a table; then move each stick and let it go, five times.
- **Pass:** rest values are stable and are not zeroed by a filter in the driver; triggers go from 0
  to 100%.
- **If it fails:** remove the line. Measure only when no stick has moved for 2 s, since otherwise
  the card shows the thumb and not the drift. Ask whether triggers should be on the card. Session
  time is counted by the agent from the connection.

### B6. Connecting, disconnecting and no controller
**Blocking · Likely**
- **Proves:** a controller that turns off and on again works without restarting the launcher. Used
  by: No controller connected, the corner. Covers design test 6.
- **Run:** `stage` with SDL on its own thread next to the Slint window; log
  `SDL_EVENT_GAMEPAD_ADDED` and `REMOVED`, with the window in front and behind.
- **User:** turn the controller off, wait 10 s, turn it on; pull the cable; switch from Bluetooth to
  cable; leave it idle until it sleeps.
- **Pass:** each event arrives in under 3 s, ten times in a row, and the press that wakes it does
  nothing else.
- **If it fails:** run SDL in the agent and send events to the interface. As a last resort, check
  the list every 2 s. For the card without a controller, see item 2 of the known list.

### B7. Tapping the Xbox button
**Blocking · Uncertain**
- **Proves:** a tap opens the launcher and comes back from a game, with nothing else reacting. Used
  by: Launcher closed, On the desk monitor, A new display, Back with a game running. Covers part of
  design test 3.
- **Run:** `pad` without a window logs the button through SDL and the undocumented XInput ordinal
  100, for a tap and for holds of 1 s and 3 s, while `agent` logs the foreground window. By default
  a tap opens Game Bar, and a [long press opens Task
  View](https://support.microsoft.com/en-us/servicing/os/windows/docs/2025/10/windows-gaming-full-screen-experience)
  (documented for Xbox mode; outside it, *[third party]*). Read the current state:
  ```powershell
  # Read only. 0 = Game Bar does not open; missing = default, on
  (Get-ItemProperty HKCU:\Software\Microsoft\GameBar -EA 0).UseNexusForGameBarEnabled
  ```
  **CHANGES THE SYSTEM:** turn it off in Settings, Gaming, Game Bar. Undo: turn it on again there.
  With Steam open, also try with "Guide button focuses Steam" off, in Steam's Settings, Controller.
  Undo: turn it on again there.
- **User:** tap ten times in each case: on the desktop, in a game, with Steam closed and open, and
  in Big Picture. Turn the controller off and on with the button. Repeat with the PlayStation
  button.
- **Pass:** ten of ten taps arrive, and neither Game Bar nor Steam takes the screen. In Big Picture,
  Steam may react and the launcher must do nothing. The press that turns the controller on can be
  told apart. A hold is not taken for a tap.
- **If it fails:** use Menu + View for everything the tap does, and change the texts that mention
  Xbox. If only Steam interferes, ask the user which of the two keeps the button. If it only fails
  on PlayStation, use the tap on Xbox and Menu + View on PlayStation. If turning the controller on
  counts as a tap, ignore the button for 3 s after a connection.

### B8. Menu + View in the background
**Blocking · Likely**
- **Proves:** the backup for the Xbox button works while another program is in front. Used by: Big
  Picture, A game opened outside the launcher, and every use of the tap if B7 fails. Covers part of
  design test 3.
- **Run:** `pad` without a window, with `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS` at `1` (it is off by
  default). Put a normal window in front, then a fullscreen one, then one as administrator. Compare
  with XInput polling and Windows.Gaming.Input.
- **User:** hold Menu + View for 1 s, ten times in each case; then press each one alone.
- **Pass:** ten of ten, with no false trigger. The agent uses less than 1% of one core.
- **If it fails:** read Xbox through XInput and PlayStation through SDL's HID driver. Then a
  keyboard shortcut.

### B9. Steam running: duplicates and the mouse
**Blocking · Uncertain**
- **Proves:** one press is one move, and Steam does not control the PC over the launcher. Used by:
  all navigation, Settings: Minimize when the mouse moves. Covers design test 4.
- **Run:** `pad` with Steam closed, then open, then with a game running. Log the number of
  controllers, repeated events, and mouse movement with the flag `LLMHF_INJECTED`
  ([docs](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-msllhookstruct)).
  In Steam, look at Settings, Controller: "Guide button focuses Steam" and the desktop layout, whose
  default can move the mouse with the stick *[third party]*.
- **User:** move the sticks and press A and B in the launcher window with Steam open.
- **Pass:** the same events with Steam open and closed, no mouse movement and no typed keys.
- **If it fails:** ignore controllers with Valve's virtual ids; ignore injected mouse movement; add
  a one-time notice asking the user to turn off the desktop layout. The launcher cannot turn it off.

### B10. Several controllers
**Changes the UI · Likely**
- **Proves:** any controller navigates, and the corner follows the last one used. Used by: Two
  controllers. Covers part of design test 3.
- **Run:** `pad` with two controllers, of different brands if possible. Match each SDL device with
  its battery in Windows.Gaming.Input through vendor id, product id and path.
- **User:** use one, then the other; turn the first off; leave a drifting one on the table.
- **Pass:** each has its own battery, none appears twice, and a stick at rest does not count as use.
- **If it fails:** two equal controllers may not be told apart: show only the battery SDL gives.
  Only buttons count as "last used".

### B11. Mouse makes way, controller brings back
**Blocking · Uncertain**
- **Proves:** real movement minimizes the launcher, and a controller button restores it. Used by:
  Settings: Minimize when the mouse moves.
- **Run:** `stage --mouse`: it minimizes above 20 pixels in 300 ms and restores on a button. Log all
  movement with its source for 30 minutes. Opening, changing resolution and hiding the pointer must
  not count.
- **User:** leave the mouse still on a desk, bump the desk, then move the mouse; press A. Repeat
  with a wireless mouse waking up.
- **Pass:** no false minimize in 30 minutes; it comes back to the front ten of ten.
- **If it fails:** raise the threshold and ignore the first 2 s after opening or a display change.
  If it does not come back, use the solution of D2. Only bring it back with Menu + View if "any
  button" disturbs other programs.

## Session C: the TV

### C1. Recognizing each display
**Blocking · Likely**
- **Proves:** the monitor and the TV have different and stable identities, with a name a person
  recognizes. Used by: A new display, Known displays.
- **Run:** `agent` logs `QueryDisplayConfig` with `QDC_ONLY_ACTIVE_PATHS` and
  `DISPLAYCONFIG_TARGET_DEVICE_NAME`: name, ids, connector and path. Run it on the monitor and on
  the TV. Quick look, without serial numbers:
  ```powershell
  Get-CimInstance -Namespace root\wmi WmiMonitorID | ForEach-Object {
    $n = -join ($_.UserFriendlyName | Where-Object { $_ } | ForEach-Object { [char]$_ })
    "$n | $($_.InstanceName) | active=$($_.Active)"
  }
  ```
- **User:** connect to the TV; try another HDMI port of the TV and of the PC; connect through the
  receiver, if there is one; restart the PC.
- **Pass:** the ids are valid and stay the same after a restart. The name makes sense.
- **If it fails:** compare maker, model and connector, and ignore the port. If the name is missing
  or belongs to the receiver, show "Display 1 (HDMI)". If two
  displays get the same name, add the connector to it.

### C2. TV off, in standby or on another input
**Changes the UI · Uncertain**
- **Proves:** the rule "opens when the display becomes active, ends when it is no longer
  active". Used by: Known displays, the whole TV session. Covers design test 1.
- **Run:** `agent` writes a line for every change in `QueryDisplayConfig`, every `WM_DISPLAYCHANGE`
  and every `GUID_DEVINTERFACE_MONITOR` notice. Quick look:
  ```powershell
  $last = $null
  while ($true) {   # Ctrl+C to stop
    $now = (Get-CimInstance -Namespace root\wmi WmiMonitorConnectionParams -EA 0 |
      Where-Object Active | ForEach-Object InstanceName | Sort-Object) -join '; '
    if ($now -ne $last) { "$(Get-Date -f HH:mm:ss.fff) [$now]"; $last = $now }
    Start-Sleep 1
  }
  ```
- **User:** wait 60 s between steps and say each one aloud or note the time: TV off with the remote;
  on; another input for 1 minute; back; off for 15 minutes (deep standby); off at the wall; cable
  out and in; PC moved to the monitor.
- **Pass:** off with the remote and on again gives one clear change each, within 10 s.
- **If it fails:** if the TV always looks connected, the automatic start only works at sign-in and
  when the cable or the TV's power changes. A tap on Xbox opens the launcher the rest of the time,
  and Exit closes it. Say so in Known displays. Turning on a TV's "HDMI-CEC" or "quick start" option
  may change the result: test it once. If switching input ends the session, wait 60 s before ending
  it.

### C3. Starting the PC with the TV
**Blocking · Likely**
- **Proves:** opening works in every starting order. Used by: Known displays, Delay before
  opening. Covers part of design test 1.
- **Run:** `agent` registered in A7, logging the first query, its time and each later event.
- **User:** four starts: TV on, then PC; PC on, then TV after 1 minute; PC asleep, then TV; PC on
  the monitor, moved to the TV while signed in. Note whether Windows asks for a PIN.
- **Pass:** the TV is identified in all four, by the first query or by a later event. Record how
  long the display takes to settle; it decides whether 5 s is a good default.
- **If it fails:** repeat the query for 60 s after sign-in. If the display settles in more than 5 s,
  raise the default delay.

### C4. Best resolution and refresh rate
**Changes the UI · Likely**
- **Proves:** the option works and can be undone. Used by: Settings: Best resolution and refresh
  rate. Covers part of design test 9.
- **Run:** list the modes with `EnumDisplaySettingsExW` and compare with Settings, Display,
  Advanced. **CHANGES THE SYSTEM:** `agent --mode best` saves the mode, tests with `CDS_TEST`,
  applies the native resolution with the highest rate, waits 15 s and restores. Undo by hand:
  Settings, Display. Compare `CDS_FULLSCREEN` with a saved change: Windows only calls it ["temporary
  in
  nature"](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-changedisplaysettingsexw),
  so log whether the mode falls when the process ends or a game changes it.
- **User:** say how long the TV stays black, whether colored text looks blurred at 120 Hz, and read
  the mode the TV shows. Check that the HDMI port of the TV has its high-bandwidth mode on.
- **Pass:** the right mode, black for under 5 s, sharp text, and the previous mode restored.
- **If it fails:** if 120 Hz blurs text (reduced color), prefer 60 Hz or let the user pick a mode.
  The agent, not the interface, must make the change, as the interface can close during a game.

### C5. HDR
**Changes the UI · Likely**
- **Proves:** HDR can be turned on and off by a program, and the launcher still looks right. Used
  by: Settings: HDR. Covers part of design test 9.
- **Run:** read the state with `DisplayConfigGetDeviceInfo`. **CHANGES THE SYSTEM:** `agent --hdr
  on`, wait 15 s, restore. Undo by hand: Win + Alt + B, or Settings, Display, HDR. On 24H2 and
  later, use `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` (16) with the single field `enableHdr`
  ([header](https://github.com/microsoft/win32metadata/blob/main/generation/WinSDK/RecompiledIdlHeaders/um/wingdi.h)).
  It was not found in `windows` 0.101, so declare it by hand. Before 24H2, use
  `SET_ADVANCED_COLOR_STATE` (10).
- **User:** compare the launcher with HDR on and off: gray whites, dark or washed-out colors.
- **Pass:** it changes in under 5 s, restores, and the launcher looks almost the same.
- **If it fails:** the user adjusts the "SDR content brightness" slider in Windows. If the look is
  still bad, HDR starts Off, or the launcher turns it on only when a game opens. If the TV has no
  HDR, hide the option.

### C6. Sound on the TV
**Changes the UI · Uncertain**
- **Proves:** the sound goes to the TV and back. Used by: Settings: Audio when opening. Covers part
  of design test 9.
- **Run:** list the outputs, and log when the TV's one appears after the display does:
  ```powershell
  Get-PnpDevice -Class AudioEndpoint -PresentOnly | Select-Object Status, FriendlyName
  ```
  **CHANGES THE SYSTEM:** `agent --audio tv` saves the default output, calls `SetDefaultEndpoint` of
  the undocumented `IPolicyConfig` for the three roles, waits 15 s and restores. Undo by hand: the
  sound icon on the taskbar. No documented link between a display and its sound output was found
  *[unverified]*: compare names and container ids.
- **User:** play a video, say where the sound comes from, and repeat with a game already open.
- **Pass:** the right output in under 5 s, open programs follow, and the previous one returns.
- **If it fails:** ask once, on the TV, which output to use. If the call fails, remove the option
  and open Windows sound settings instead. Windows may already switch by itself: then the feature is
  only needed for the way back.

### C7. Undoing after Exit, TV off and a crash
**Blocking · Uncertain**
- **Proves:** the PC never stays with the TV's sound or mode at the desk. Used by: the whole TV
  session. Covers the rest of design test 9.
- **Run:** **CHANGES THE SYSTEM.** `agent --session` applies C4, C5 and C6 and saves the previous
  state on disk first. End it in four ways: Exit; `Stop-Process` on the probe; TV off; PC restart.
  Then start it again. Undo by hand: the steps in C4, C5 and C6.
- **User:** turn the TV off, move the PC to the monitor and check sound, resolution and HDR there.
- **Pass:** after each ending and a new start, everything is back. A second crash does not save the
  TV's state as the "previous" one.
- **If it fails:** restore only the sound, and keep the best mode and HDR on the TV for good.
  Windows keeps settings per display, so the monitor is not affected *[unverified; this check
  confirms it]*.

### C8. The app's own changes and false endings
**Blocking · Uncertain**
- **Proves:** changing mode or HDR does not look like the TV leaving, and the window survives it.
  Used by: the TV session, main screen.
- **Run:** `stage` open while `agent --session` runs. Log display events, the window size and lost
  graphics devices. **CHANGES THE SYSTEM**, with the undo of C4 and C5.
- **User:** say whether the image flickers, moves or stays black.
- **Pass:** the TV disappears for less than the waiting time, the window ends up covering the whole
  screen, and nothing needs a restart.
- **If it fails:** ignore display events for 10 s after each own change. Make all changes before the
  window opens. If the graphics device is lost, the interface restarts on the same game.

### C9. Idle screen, screen saver and notifications
**Blocking · Uncertain**
- **Proves:** the TV does not turn off, and the PC does not sleep, while only the controller is
  used. Used by: main screen, Opening a game, the TV session.
- **Run:** read the times, then log `GetLastInputInfo` while the controller is in use:
  ```powershell
  powercfg /query SCHEME_CURRENT SUB_VIDEO VIDEOIDLE
  powercfg /query SCHEME_CURRENT SUB_SLEEP STANDBYIDLE
  ```
  **CHANGES THE SYSTEM:** set the screen to 1 minute in Settings, Power. Undo: the previous value.
- **User:** use only the controller for 3 minutes; then leave it alone. Send a message to the PC and
  say whether the notification covers the launcher.
- **Pass:** the screen stays on while in use. Reports differ between controllers *[third party]*.
- **If it fails:** call
  [`SetThreadExecutionState`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-setthreadexecutionstate)
  on each controller input. It does not stop the screen saver. After real inactivity, let the TV
  turn off; the launcher must then come back in the same place. Use Windows' Do not disturb.

## Session D: games

Choose up to six installed games that cover: a simple one; one with its own launcher (Rockstar, EA
or Ubisoft); one with anti-cheat (EA SPORTS FC has it); the heaviest; one without a store; one that
asks for administrator. **Run each game once** and fill in D1 to D5 in the same run:

1. Start it from `stage`, with `agent` logging processes, windows and the foreground.
2. Reach the main menu. Tap Xbox, choose Resume. Do the same with Menu + View for 1 s.
3. Go back to the launcher again. Close it through the probe if there is no anti-cheat, or in the
   game's menu.
4. Wait 60 s for the end to be detected and for the launcher to come back.

### D1. Opening and finding the game window
**Blocking · Uncertain**
- **Proves:** the art stays until the game appears, and 60 s is enough. Used by: Opening a game, The
  game didn't open.
- **Run:** `steam.exe -silent steam://rungameid/<id>`. `agent` logs each process in the install
  folder and each visible window with its size. `EnumWindows` and `QueryFullProcessImageNameW` with
  `PROCESS_QUERY_LIMITED_INFORMATION` are enough.
- **User:** press A in the launcher. Say when the launcher of the game, the first image and the menu
  appear. In one run, press B while it opens.
- **Pass:** the first large window of the game is found in under 60 s, comes to the front without
  help, and there is no flash of the desktop.
- **If it fails:** count the game's launcher as "opened" and show it. Raise the limit to 120 s and
  accept a game that appears after the message. For B while opening, keep watching: the game takes
  the screen when it is ready.

### D2. Coming back to the front
**Blocking · Uncertain**
- **Proves:** the launcher appears after a game closes, and with a tap on Xbox or Menu + View, from
  a game and from the desktop. Used by: Back with a game running, Launcher closed, Minimized by the
  mouse, the end of every game. Covers design test 2.
- **Run:** try in this order and log each result: `SetForegroundWindow` from the interface; the
  agent starting the interface; the agent calling
  [`AllowSetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow);
  minimizing the game first with `ShowWindowAsync`; sending a harmless key with `SendInput` first
  *[third party]*. Windows [only allows
  it](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow) in
  listed cases, such as "received the last input event". Whether a controller counts is unverified.
- **User:** play for 5 minutes with only the controller before each try, then use the tap and Menu +
  View. Repeat on the desktop with the launcher closed and minimized. Try games in fullscreen,
  borderless and exclusive modes if the game has them.
- **Pass:** ten of ten in each case; the launcher has the keyboard focus and the game is not on top.
- **If it fails:** keep the launcher open behind the game instead of closing it, so that it is next
  in line. Combine it with the method that worked. If only the buttons fail, keep the automatic
  return and tell the user to close the game to come back. This changes a promise of the design, so
  ask the user.

### D3. Detecting the end of a game
**Blocking · Uncertain**
- **Proves:** the launcher comes back only when the game has really ended. Used by: return after a
  game, "Running", hours of other games. Covers design test 7.
- **Run:** `agent` records start and end of every process whose path is in the install folder, and
  compares with `HKCU:\Software\Valve\Steam\Apps\<id>` (`Running`). Also log processes outside the
  folder: the EA app and Rockstar's launcher stay open. `dummy --respawn` covers restarts.
- **User:** play for a minute, quit in the game's menu, and say when the game is gone.
- **Pass:** the end is found within 10 s, with no false end while the game changes from its launcher
  to the game. Processes with anti-cheat still show their path.
- **If it fails:** wait 15 s after the last process before deciding. If the path cannot be read, use
  the process name, then Steam's registry value. If a launcher in the folder stays open, only
  processes that own a large window count.

### D4. Back in the middle of a game, and Resume
**Blocking · Uncertain**
- **Proves:** the game survives going to the launcher and back. Used by: Back with a game running,
  Main screen with a game running, See other games.
- **Run:** after D2, activate the game's window and log its state. Log what the game receives while
  the launcher is in front: programs that use XInput may read the controller even behind another
  window.
- **User:** in the game's menu, tap Xbox, move around the launcher for a minute, Resume. Say
  whether the game paused, moved on its own, kept its sound or lost its image or controller.
- **Pass:** Resume works five of five, and the game does not react to the launcher's navigation.
- **If it fails:** if games react behind the launcher, remove "See other games" and keep only the
  small menu, where few presses are needed. If Resume fails in exclusive mode, recommend borderless
  for that game. The buttons that go back also reach the game and may open its map or pause it: that
  cannot be avoided.

### D5. Closing a game politely
**Changes the UI · Uncertain**
- **Proves:** "Close game" works without losing progress. Used by: Confirm closing, Closing, Opening
  another game while one is running.
- **Run:** `PostMessageW(WM_CLOSE)` to the main window. Log how long it takes and which windows
  appear. Test first with `dummy --confirm-close`.
- **User:** stay in the main menu, with progress saved. Say whether the game asked something.
- **Pass:** it closes in 10 s, or shows its own question in view of the user.
- **If it fails:** many games ignore the message or ask "Do you want to quit?". If the question
  cannot be told apart from silence, bring the game to the front whenever it still responds.

### D6. Frozen game and forced close
**Changes the UI · Likely, Uncertain with anti-cheat**
- **Proves:** "isn't responding" is true and Force close works. Used by: The game froze.
- **Run:** with `dummy --hang` and `dummy --ignore-close`: `IsHungAppWindow`, then
  `TerminateProcess` on every process of the folder. For a game with anti-cheat, only ask for
  `PROCESS_TERMINATE` access, do not use it, and close the handle. Skip this if the user prefers not
  to risk it.
- **User:** nothing with `dummy`; authorize the request on the real game.
- **Pass:** both fakes are told apart and closed. The real game allows the access.
- **If it fails:** use two texts: "isn't responding" and "is still open". When access is denied,
  show "Windows doesn't allow closing this game" with a button to bring it to the front.

### D7. Games that run as administrator
**Changes the UI · Unlikely**
- **Proves:** what happens when Windows asks for permission. Used by: Opening a game, Closing,
  Resume.
- **Run:** `dummy` started as administrator, then the real game. Log whether its path can be read,
  whether `WM_CLOSE` arrives and whether the tap and Menu + View still work.
- **User:** open it, and look for the permission screen. Try to accept it with the controller.
- **Pass:** it opens without a prompt and can be brought back and closed.
- **If it fails:** the permission screen needs a mouse or keyboard, and a normal program cannot send
  messages to one with higher rights. Do not run the launcher as administrator. Mark the game in
  Game options as "needs a keyboard to open", or let the user turn the requirement off for that
  game. Hide Close game when it cannot work.

### D8. Steam not ready, and Big Picture
**Changes the UI · Uncertain**
- **Proves:** the message after 60 s leads somewhere. Used by: The game didn't open.
- **Run:** log time and windows with Steam closed; with a pending update; offline; with a game that
  asks which version to open. Then `steam://open/bigpicture`, and log its window and its end.
- **User:** cause each case and solve it using only the controller. Do not sign out of Steam unless
  the password is at hand. A cloud conflict is hard to cause: note it as not tested.
- **Pass:** Big Picture opens in front, the pending question appears in it, and Menu + View
  returns to the launcher.
- **If it fails:** pass `-silent` only when Steam is already open. If the question stays in a normal
  Steam window, bring that window to the front and say that the mouse is needed. Start
  Steam with the agent if a cold start takes most of the 60 s.

### D9. Games and programs without a store
**Changes the UI · Uncertain**
- **Proves:** they open, count hours and return like Steam games. Used by: Choose games: PC
  programs, main screen.
- **Run:** open each shortcut with `ShellExecuteExW` and keep the process id. Test one real game,
  one program that is already open (a browser) and one that opens through an updater (Discord).
- **User:** open and close each one.
- **Pass:** the game is followed from start to end and its hours match the clock.
- **If it fails:** a program that only wakes an open copy ends at once: do not show "Running" or
  hours for it. For a game started by a launcher elsewhere, let the user pick the game itself with
  Add game.

### D10. A second game
**Changes the UI · Likely**
- **Proves:** "Close it and open the other". Used by: Opening another game while one is running.
- **Run:** two `dummy` windows, the first with `--confirm-close`, then two real games without
  anti-cheat. Also open a game outside the launcher, through Steam.
- **User:** ask for the second game with the first in its menu.
- **Pass:** the second only opens after the first ends; a game opened outside is recognized.
- **If it fails:** the mockup goes straight to the second game: show Closing first and stop if the
  first does not end. Ignore games opened outside the launcher.

### D11. TV turned off, or changed by the game
**Changes the UI · Uncertain**
- **Proves:** the game is left alone when the TV session ends, and the game's own settings do not
  break the undo. Used by: the TV session.
- **Run:** `agent` logging while the TV goes off and on with a game open; then a game that changes
  resolution or HDR by itself.
- **User:** turn the TV off for 1 minute in the game's menu, and on again.
- **Pass:** the game is still open, and a tap on Xbox finds it. After it closes, mode and HDR are
  the ones of the session.
- **If it fails:** apply the session's mode again after each game. If the game closes or moves by
  itself, there is nothing to do in the launcher: record it.

## Session E: the look

Use `stage` with real art from A3, at the TV's native resolution, seen from the couch.

### E1. Showcase inside Slint at 4K
**Blocking · Likely**
- **Proves:** the chosen approach works. Used by: every version of the main screen, With 2 games,
  With 3 games. Covers design test 5.
- **Run:** draw 9 covers in wgpu with perspective, rounded corners and shadows, with the
  measurements in the design, as a texture given to Slint or in its [rendering
  callback](https://docs.slint.dev/latest/docs/rust/slint/wgpu_30/). Test 1, 2, 3 and 30 games and
  hold a direction. Record frame times with the probe's own clock or PresentMon.
- **User:** say whether the movement is smooth at 60 and 120 Hz, and whether edges are jagged.
- **Pass:** 99% of frames in 16.6 ms at 60 Hz and 8.3 ms at 120 Hz; under 100 ms from press to
  motion. When still, almost no use of the graphics card.
- **If it fails:** draw at 1440p and enlarge; limit the interface to 60 Hz; use fewer neighbors. If
  the integration is unstable, draw the whole main screen in wgpu and use Slint for the rest, or
  reconsider Tauri 2.

### E2. Art, blur, color and transition
**Changes the UI · Uncertain**
- **Proves:** the mockup's look survives real files. Used by: main screen, the "selected" screens,
  Opening a game, Closing, Game without cover art.
- **Run:** show side by side the 300x450, 600x900 and larger covers; the blurred background; the
  transition that grows to the full screen in 700 ms; a white cover; a cover without art. Repeat
  with HDR on.
- **User:** choose the smallest cover that still looks good. Look for bands in the dark gradient and
  for white text that is hard to read.
- **Pass:** the user accepts the look with the files the PC really has.
- **If it fails:** use a larger source (A3); keep part of the blur in the opening screen, where a
  1920x620 image covers 3840x2160; add slight noise against bands; darken bright art more.

### E3. Text size and edges of the TV
**Changes the UI · Uncertain**
- **Proves:** everything can be read from the couch and nothing is cut. Used by: all screens,
  Settings: Text size, Large text and PlayStation icons.
- **Run:** show the main screen, the hints, the card, Settings and Choose games in both text sizes.
  The smallest label is 1.3% of the width: 50 pixels at 4K. Also show a line at each edge.
- **User:** sit on the couch; read each screen aloud; say whether the four lines at the edges
  appear.
- **Pass:** all text is readable in Normal, and the four lines are visible.
- **If it fails:** increase the smallest sizes or make Large the default. If edges are cut, set the
  TV to "Just scan" or "1:1"; if it has no such option, move the corners inwards. Make Choose games
  follow Text size.

### E4. Languages, clock and settings that change at once
**Changes the UI · Likely**
- **Proves:** language, icons, animation and order change without a restart. Used by: Settings:
  Appearance, Sort by, Button icons, the clock, Choose games.
- **Run:** read the display language with `GetUserPreferredUILanguages`
  ([docs](https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getuserpreferreduilanguages)),
  not the regional format, which can differ. List every text in the three languages with the
  mockup's sizes, plus long game names and names with ™ or non-Latin letters. Turn on Reduced
  animations. Read the clock with `GetTimeFormatEx`.
- **User:** look for cut text in Settings and for wrong accents; confirm 24-hour time.
- **Pass:** the launcher opens in the Windows display language; nothing is cut in Portuguese or
  Spanish with Large text; all letters appear.
- **If it fails:** let long names take two lines or end in "…". Pack a font with the app: the mockup
  prefers Inter, which Windows does not have. If a text does not change at once, reopen the
  interface on the same screen.

### E5. Memory, graphics use and time to come back
**Blocking · Likely**
- **Proves:** the launcher does not weigh on a game. Used by: the goal of the design, the choice
  between closing and staying idle.
- **Run:** with the heaviest game open, measure the agent, and the interface idle and closed. Then
  time the interface from start to first image.
  ```powershell
  Get-Process agent, stage -EA 0 | Select-Object Name, CPU,
    @{n='MB'; e={[math]::Round($_.WorkingSet64 / 1MB)}}
  Get-Counter '\GPU Process Memory(*)\Dedicated Usage' -EA 0 |
    Select-Object -Expand CounterSamples | Where-Object CookedValue -gt 50MB
  ```
- **User:** play the same scene with and without the launcher open.
- **Pass:** agent under 30 MB and 1% of one core; idle interface with no graphics use; no visible
  difference in the game; under 1.5 s to come back when closed.
- **If it fails:** if it uses much graphics memory when idle, release the art or close it. If
  closing makes D2 fail or takes too long, keep it open without art.

### E6. Navigation sounds
**Nice to know · Likely**
- **Proves:** the option Sounds. Used by: Settings: Appearance.
- **Run:** `stage --sounds` plays a short sound on each move, before and after C6 changes the
  output.
- **User:** say whether the sound is late or cut at the start; TVs may take time to wake their
  audio.
- **Pass:** it feels immediate and follows the change of output.
- **If it fails:** keep the audio stream open while the launcher is in front, reopen it when the
  output changes, or remove the option. It is already off by default.

## Session F: power and installation

Last, because these checks interrupt the session. Save everything first.

### F1. Putting the PC to sleep
**Changes the UI · Uncertain**
- **Proves:** "Put the PC to sleep". Used by: Sleep, shut down or exit.
- **Run:** look at `powercfg /a` from A1. **CHANGES THE SYSTEM**, undone by waking the PC: `agent
  --sleep` turns on the shutdown privilege and calls
  [`SetSuspendState`](https://learn.microsoft.com/en-us/windows/win32/api/powrprof/nf-powrprof-setsuspendstate)
  with all three values false.
- **User:** confirm that it slept and did not hibernate; use the PC's power button to wake it.
- **Pass:** it sleeps in 10 s, five of five, and stays asleep for 10 minutes. A connected controller
  does not wake it.
- **If it fails:** on a PC with only "S0 low power idle" the call can fail *[[third
  party](https://github.com/xbmc/xbmc/pull/31097)]*: turn the screen off instead, which leads to
  sleep. If neither works, remove the option.

### F2. Waking up, the PIN and the launcher
**Changes the UI · Uncertain**
- **Proves:** what the user finds on the couch after sleep and after a start. Used by: the TV
  session.
- **Run:** `agent` logs `WM_POWERBROADCAST`, the unlock, the displays and the controllers after
  waking. Read whether Windows asks for sign-in:
  ```powershell
  powercfg /query SCHEME_CURRENT SUB_NONE CONSOLELOCK
  ```
- **User:** try to wake the PC with the controller, then the keyboard or the button. Decide whether
  to turn off sign-in after sleep, in Settings, Accounts, Sign-in options. Signing in automatically
  at startup makes the PC less protected: it is the user's decision and is not done here.
- **Pass:** after waking, the launcher or the game is on the TV, the controller works, and sound and
  mode are right.
- **If it fails:** run the session's start steps again after waking. If the controller cannot wake
  the PC, which is usual, tell the user in the sleep option. The app cannot type a PIN.

### F3. Shutting down
**Changes the UI · Likely**
- **Proves:** "Shut down the PC". Used by: Sleep, shut down or exit.
- **Run:** **CHANGES THE SYSTEM**, undone by turning the PC on: `agent --shutdown` turns on the
  privilege, undoes the session and calls
  [`ExitWindowsEx`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-exitwindowsex)
  without forcing. Test with nothing open, then with Notepad holding unsaved text.
- **User:** close everything; say whether Windows shows a screen that needs the mouse.
- **Pass:** it shuts down without questions, and the next start has the right sound and mode.
- **If it fails:** close the game first with the D5 steps, then shut down.

### F4. Installing and opening for the first time
**Nice to know · Likely**
- **Proves:** the program can reach the PC and open. Used by: the first run.
- **Run:** with a release build of `stage`: run it as built, then a copy downloaded with a browser.
  Windows Defender may also examine it. Put it in `%LOCALAPPDATA%\Programs`, create a Start menu
  shortcut (delete both afterwards), and open it twice.
- **User:** say which warnings appear, and whether "More info, Run anyway" exists.
- **Pass:** at most one warning, only for the downloaded copy, and a second copy does not open.
- **If it fails:** build on the PC itself, or remove the mark with `Unblock-File` after checking the
  file. Do not add an exception to Defender without asking. A certificate only matters if other
  people will use it.

### F5. Settings, language and leaving everything as before
**Nice to know · Likely**
- **Proves:** the settings file survives a crash, and the PC is as it was. Used by: every setting.
- **Run:** write a file in `%APPDATA%\tv-launcher` to a temporary name and rename it, stopping the
  probe 50 times in the middle. Then list what the checks left behind:
  ```powershell
  Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run | Select-Object TvLauncher*
  Get-ChildItem $env:APPDATA\tv-launcher, $env:TEMP\tv-checks -EA 0
  ```
- **User:** confirm sound, resolution, HDR, screen time, Game Bar and Steam options.
- **Pass:** the file is never empty or broken, and nothing from the checks remains.
- **If it fails:** keep one previous copy and read it when the main one is broken.

## Coverage

**Design tests**

| Design test | Checks |
|---|---|
| 1. TV off, standby, input, sign-in | C2, C3 |
| 2. Returning to the launcher | D2 |
| 3. The real controller | B1 to B5, B7, B8, B10 |
| 4. Steam running | B9, D4 |
| 5. Showcase in 4K | E1 |
| 6. Connecting and disconnecting | B6 |
| 7. Own launcher or anti-cheat | D3 |
| 8. Steam files | A2, A3, A4 |
| 9. HDR, refresh rate and sound | C4, C5, C6, C7 |

**Mockup screens**

| Screen | Checks |
|---|---|
| First use | A2, A3, A5, A6, F4 |
| A new display; Known displays | B7, C1 |
| A game opened outside the launcher | B7, B8 |
| Choose games; PC programs | A2, A3, A5, A6, E3, E4 |
| Searching for games; New games found | A5 |
| Add game; Add game: the file; Game added, with and without images | A5, A6, D9 |
| Main screen; game selected; 2 or 3 games | A3, A4, E1, E2 |
| Button hints; Large text and PlayStation icons | B1, E3 |
| Game without cover art | A6, E2 |
| Controller card; Two controllers; Battery in bars | B2 to B5, B10 |
| Game options (hide); No games chosen | F5, E4; no risk in Windows |
| Sleep, shut down or exit; both with a game running | F1, F2, F3, C7 |
| Settings: all five categories | Next table |
| Opening a game; Main screen while a game opens; Another game while one is opening | D1, E2 |
| The game didn't open | D8 |
| Back with a game running; Main screen with one | B7, B8, D2, D4 |
| Opening another game while one is running | D10 |
| Confirm closing; Closing; The game asks before closing; The game froze | D5, D6, D7 |
| Low battery; in bars; when opening a game | B2, B4 |
| No controller connected | B6 |
| The TV turns on; The TV turns off; On the desk monitor | B7, C1, C2, C3, C7, D11 |
| Minimized by the mouse | B11 |
| In the game; The game closed | D2, D3, D4, D11 |
| Steam Big Picture | D8 |
| Launcher closed (Exit) | B7, B8, C7 |
| PC asleep; PC off | F1, F2, F3 |

**Settings**

| Option | Checks |
|---|---|
| Known displays: start automatically | C1, C2, C3 |
| Delay before opening | C3 |
| Best resolution and refresh rate; HDR | C4, C5, C7, C8 |
| Steam; Choose games; Sort by | A2, A4, A5, E4 |
| Button icons; Low battery warning | B1, B4 |
| Language; Animations; Text size; Sounds | E3, E4, E6 |
| Audio when opening | C6, C7 |
| Start with Windows | A7, C3 |
| Minimize when the mouse moves | B9, B11 |

## Results

Fill in on Windows. **Result:** pass, partial, fail or not tested. **Evidence:** the number, message
or log line that proves it, without personal data. **Decision:** what changes in the design, once
the user agrees. For session B, write the controller and the connection; for D, the game.

| Id | Result | Evidence | Decision |
|---|---|---|---|
| A1 | pass | Windows 11 Pro 26H2, build 26300. Smart App Control off in the registry. GTX 1660 SUPER, 16 GB of RAM. Rust 1.101, Build Tools 2022 and Git installed; an unsigned "hello world" built on the PC ran | None |
| A2 | partial | Both installed games and 228980 listed once, all with state 4. The launcher lists each installed game once and leaves 228980 out; a game installed later showed in the next listing. Not compared while updating | Skip 228980, as designed. While a game updates: phase 4 |
| A3 | partial | Local covers are 300x450 (some 600x900) and backgrounds 1920x620. The Steam servers have 600x900 and 3840x1240 for all 4 games installed on this PC | Proposed: download the 2x files; the cover is still enlarged 1.5 times at 4K, to judge in E2 |
| A4 | partial | `Playtime` and `LastPlayed` found in localconfig.vdf. For one game its date was 3 days older than `LastPlayed` in the appmanifest | Proposed: hours from localconfig.vdf, date from the newest of the two files |
| A5 | pass | The Start menu has no shortcut for the 2 games without a store; both are found in `C:\Games`, where the largest .exe is the game once installers, uninstallers and anti-cheat are ignored. The Start menu and the installed list give 12 programs more, in 0.23 s with the games | The game folders come first. Store apps are not listed, as they have no program to watch |
| A6 | partial | Icons are really 256x256 and product names are exact. Both games without a store get the exact name, cover and background from the Steam store. A game that is not found shows a card with a color and no name. SteamGridDB not tested, as it needs a key | Search Steam first and make the SteamGridDB key optional. Icons as covers: phase 6 |
| A7 | partial | The row of the settings put the program in the Run key and took it out, with its path in quotes; turned off in Windows, it shows as off. `tv-launcher.exe` has no console | Run key of the user. Left: a real sign-in |
| B1 | partial | GameSir-vendor pad (VID 3537, PID 1098) on USB, very probably its 2.4 GHz dongle. Windows calls it "Xbox 360 Controller for Windows"; the real model is not exposed. Buttons not pressed yet | Proposed: show "Xbox controller". Model to be confirmed by the user |
| B2 | fail | Same pad. XInput: wired, full. Windows.Gaming.Input: 1000 of 1000, which looks like a placeholder. No battery property in Windows | Proposed: treat XInput "wired" as "no battery information" and show only the icon. SDL would probably report a false 100% |
| B3 | partial | Same pad. Seen as wired USB; only the text "2.4G" suggests a dongle. No charging state | Proposed: leave connection and charging out when unknown |
| B4 | fail | Same pad. No battery level, so no warning and no time left | Proposed: hide both for controllers without battery information |
| B5 | partial | Same pad. 636 samples in 10 s, all exactly 0. The pad may have been off or have its own dead zone. The card shows the largest distance in the last 2 s without use, and the time since it connected | A stick that was moved shows no drift. To see: the real sticks |
| B6 | | | |
| B7 | partial | XInput ordinal 100 answers; **the real button was not pressed**. With a simulated controller, a tap was recognized over fake games, the four real games and Big Picture. `UseNexusForGameBarEnabled` was missing, and is 0 since 2026-12-28, so that Windows does not open Game Bar | The tap opens the launcher. If the real button fails, Menu + View does the same and the texts that mention Xbox change. The user still has to turn off "Guide button focuses Steam" in Steam |
| B8 | partial | XInput is read every 15 ms from a process without a window. With a simulated controller, Menu + View for 1 s brought the launcher from Big Picture and from a fake program in full screen; the real buttons were not pressed. With the interface closed and a controller simulated, the agent used 0.17 s of processor in 20 s | XInput for input in the background |
| B9 | partial | Steam open without a game: no virtual controller | To repeat with a game running |
| B10 | partial | One pad listed once in XInput, Windows.Gaming.Input, HID and raw input. The card with two controllers was seen with sample data | Each slot of XInput is a controller, and only a button or a stick that moves counts as use. A second controller is still to test |
| B11 | partial | With the pointer moved by a program: 10 pixels did nothing, 200 minimized the launcher, and A brought it back without opening a game, 2 of 2. Later also on a display that was not chosen, where 200 pixels with a button held did nothing, 1 of 1 | More than 20 pixels in 300 ms, and nothing counts for 2 s after the display changes or the launcher comes. To see: a real mouse and bumps of the desk |
| C1 | partial | Monitor identified with valid EDID ids and connector. The TV seen before is stored with its own ids and name. A virtual display driver is installed | Proposed: ignore virtual displays in Known displays |
| C2 | partial | Not tested on the TV. Played by the monitor: gone for 5 s, the launcher minimized and came back, 2 of 2; gone for good, it closed and undid everything after 11.5 s, 2 of 2 | To see on the TV: whether Windows notices the remote |
| C3 | partial | Played by the monitor: the launcher opened 7.3 s after the display connected, with the delay of 5 s. The displays are asked for every 2 s in the first minute | To see: the PC starting with the TV on |
| C4 | partial | From the stored EDID of the TV: up to 3840x2160 at 60 Hz, no 120 Hz. Windows also has a 4K 30 Hz mode saved for it. On the monitor, 144 to 60 Hz with `CDS_FULLSCREEN` took 0.2 s, and so did undoing it, from the same process or another. **With the process killed, Windows went back to 144 Hz by itself** in 0.2 s | Always change the mode as temporary. To see on the TV: 4K at 60 Hz |
| C5 | partial | The stored EDID announces HDR10 and HLG over HDMI 2.0. The monitor has no HDR, so changing it was not tested | To test on the TV |
| C6 | partial | A display and its sound output have the same container id, and no other output has it. `IPolicyConfig` moved the three roles from the headset to the monitor and back in 0.02 s each, confirmed by reading them | Match by container id. To see on the TV: how long its output takes to appear |
| C7 | partial | On the monitor: after Exit, after the display left and after the agent was ended twice in a row, mode and sound went back to those of the desk, 2 of 2 each. The mode went back by itself; the sound, when the agent started again | What is changed for good is on disk before the change. To see on the TV: HDR |
| C8 | partial | On the monitor, changing the rate gave one `WM_DISPLAYCHANGE` each time, and the display never left `QueryDisplayConfig`. The launcher always ended up covering the whole screen | Wait 10 s before ending the session, as a TV may leave for longer. The agent also corrects the size of the window |
| C9 | partial | Screen set to turn off after 1 minute: on during 93 s of simulated controller, off 41 s after it stopped. Sleep never, no screen saver file. Notifications not tested | `SetThreadExecutionState` at most every 30 s, while the controller is in use |
| D1 | partial | Time from the button to the game in front: Split Fiction 4 s, Counter-Strike 2 9.5 s, EA SPORTS FC 27 3 s, Forza Horizon 6 6.5 s. All took the front by themselves. Forza shows a window of 622x302 first and then opened in a window of 1456x939, not in full screen. The "Starting game" window of Steam was under the opening screen: seen 167 times in 2 runs with a fake Steam, never above | The opening screen covers other windows for up to 10 s. Forza has to be set to full screen in its own options. Not tested: Steam closed |
| D2 | partial | Called with a tap: in front in 0.02 s over FC 27 and Forza, which allow it directly, and in 0.35 s over Split Fiction and Counter-Strike 2, which had to be minimized first. After closing, in front at once in 4 of 4. Fake windows and games: see phases 2 and 3 | Use all the methods from the agent. Never send the key while a game runs. Keep the interface open behind the game. Not tested: from the desktop with a game open, and after playing with only the controller |
| D3 | pass | Processes gone 1 to 3.4 s after each of the four games was asked to close, end confirmed 5 s later, no false end. Each has one process in its folder. Fake game whose small window gives way to another process: no false end | Watch the processes inside the game folder and wait 5 s |
| D4 | partial | Resume brought back the four games at the size that they had, in 0.2 s. Fake games: 6 of 6, and they received no key | Restore the window before giving it the front, and wait until the button is released. Not tested: whether a real game reacts to the controller while the launcher is in front, as the simulated one only reaches the launcher |
| D5 | pass | `WM_CLOSE` closed the four games from their first screens, without a question. Fake game that asks something in a new window: the question got the front, 2 of 2 with Yes and 1 of 1 with No | Ask with `WM_CLOSE`. Not tested: closing in the middle of a real match or with progress not saved |
| D6 | pass | Fake games: one that ignores the request, 2 of 2, and one that stops answering, 2 of 2. One that was already frozen in front: the tap brought the launcher, 2 of 2 with the mouse moved after it froze, and 2 of 2 after a click, when Windows shows a window of its own (class `Ghost`) in its place. That one only obeys to `SC_MINIMIZE`. The message came after 10 s and Force close ended all. No real game had to be forced | Two messages: "is still open" if the game answers Windows, and "isn't responding" if not. Not tested: a game that Windows does not allow ending |
| D7 | partial | Windows refuses to put the launcher behind a window of a program that runs as administrator (error 5), so it stayed over the game, which had the front. Two real games were set to run as administrator and showed the permission screen each time; without that, both opened with no question, 1 of 1 each | If refused, the launcher goes behind every window. The permission screen needs a mouse or keyboard, so it is better to turn the requirement off for the game. Not tested: closing such a game from the launcher |
| D8 | partial | Big Picture opened over the launcher: a tap did nothing, and Menu + View brought the launcher back, 1 of 1. A fake Steam with a window of its own in front: after 60 s the message came to the front, and "Try again" opened the game, 2 of 2. Windows sometimes leaves that window behind the launcher: the message came the same way, 1 of 1 | As designed. Not tested: Steam closed, a real sign-in or update |
| D9 | partial | FC 27 and Forza Horizon 6, from a folder without a store: opened from their largest program, followed to their end and their time saved, 1 of 1 each | The rule of the largest program works for both. Programs like a browser: phase 6 |
| D10 | pass | Fake games: the second opened only after the first ended, 3 of 3. With No in the question of the first, it stayed and the second did not open 61 s later, 2 of 2. The same if the user goes back to the first without the launcher, 1 of 1 | Close the first, wait for its end and open the second |
| D11 | partial | Played by the monitor with fake games: the display left and the game stayed open; back, only the sound moved, and a tap showed the menu of the game, 2 of 2. A game that chose 120 Hz: the mode of the session was back 5.7 s after it ended, 2 of 2 | Apply the mode again after each game, once it is sure that the game ended |
| E1 | partial | Slint 1.19 with wgpu 30, drawing at 3840x2160 on the 1080p monitor at 144 Hz. Whole main screen with 1, 3 and 30 games: at least 99.87% of frames within 16.6 ms, p99 of 7.4 ms at most, at most 17.4 ms from press to motion, 1 frame drawn while still. The version with every screen, with 30 games: all the frames within 16.6 ms and p99 of 7.5 ms, 2 of 2 | Draw at full 4K. Not tested: the user's opinion of the look and movement; output to the TV (phase 5) |
| E2 | partial | Compared with the prototype in pictures: real art of the 3 installed games, a white cover, a game without art, and the art growing to the full screen, in three languages. Slint turns off its own animations when "Animation effects" is off in Windows, as on this PC | Animations follow a clock of the launcher. To confirm: the user's opinion. HDR and bands on the TV: phase 5 |
| E3 | partial | Every screen seen at 1920x1080 in the three languages, with normal and large text: nothing cut, and long names end in "…" | To see from the couch: the size of the text and the edges of the TV |
| E4 | pass | Each of the 13 settings with values went through all of them in the open launcher, and each change was saved at once, 2 of 2, and again with the categories as tabs. The choices of the tray opened the settings and choose games, with the interface open, closed and over a game, changed the start with Windows and ended the launcher, with the messages that a click sends. The language is that of the display of Windows | The font is Segoe UI, which every Windows 11 has |
| E5 | partial | Agent alone: 13 MB in use, 0.13% of one core. Interface still: no processor use, 145 MB, and 111 MB of graphics memory on a small screen. From the call to the first image: 0.7 s | Left: graphics memory at 4K, and the same scene of a game with and without the launcher |
| E6 | partial | A sound of 60 ms, made in memory, was asked for at each press while the option was on | Off by default. To hear: the delay on the TV |
| F1 | partial | S3 is available; hibernation is off, so sleep cannot become hibernation. The menu asked for sleep 1 s after the buttons were released, 2 of 2, and Windows gives the right to do it | Left: a real sleep |
| F2 | partial | Windows does not ask for sign-in after sleep on mains power | Waking with the controller still to test |
| F3 | partial | The menu asked to shut down, 2 of 2. With a game open it asked first, and Cancel did nothing | Left: a real shutdown |
| F4 | partial | Installed with another name, installed again over the running launcher and uninstalled from the installed copy, 2 of 2: both programs, the shortcut and the start with Windows came and went, and the choice of the user and the data stayed | `tv-launcher --install`, without an installer. Left: a copy downloaded with a browser |
| F5 | pass | A program that saved the settings without pause was ended 50 times, 2 of 2: the file was always whole, and the next one could save | A new file renamed over the old one |
