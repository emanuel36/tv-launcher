# Decisions

History of the design conversation, from 2026-12-24 to 2026-12-28.

## Why this exists

The user plays on a PC that is sometimes connected to the TV and sometimes to a desk monitor. They
used Playnite only as a launcher for the TV and wanted something simpler, more efficient and more
modern, whose layout adapts to the number of games, and asked whether Rust was viable. A script that
opens Playnite only on the TV was offered as the cheap path; it would not solve the layout or the
simplicity.

## Main screen

1. **Rejected:** a first round with Stage (large art and a row of covers), Mosaic (every game in a
   grid) and Panels (edge-to-edge strips). The user wanted a very modern design, with the selected
   game highlighted in the center and the others visible around it, that works with 2 or 3 games
   and with many.
2. **Chosen:** Showcase, from twelve proposals. Cinema had been recommended.
3. **Not chosen:** Cinema, Arc, Deck, Reel, Dock, Curtain, Honeycomb, Stack, Marquee, Diagonal and
   Gallery.

## Other screens

| Screen | Chosen | Not chosen |
|---|---|---|
| Controller stats | Discreet | Own page; fixed strip |
| Settings | Columns | Side panel; one at a time |
| Choose games | Grid | Shelves; one by one |

- **No controller:** a full-screen message was rejected. The user wants only a mark on the icon.
- **Choose games:** requested by the user. It replaced a hidden games list and a shortcuts folder
  as the main way to add games.
- **Languages:** the launcher supports English and Portuguese (Spanish came later). The repository
  is in English only.
- **Sample games:** the five in the prototype were picked by the user: Forza Horizon 6, EA SPORTS
  FC 27, Red Dead Redemption 2, Split Fiction and Grand Theft Auto VI. The last one had no PC
  version announced in December 2026.

## Features

Chosen and declined features are listed in the design. The user turned these on beyond the
recommendation: moving out of the way when the mouse is used, several controllers, best refresh
rate, HDR and navigation sounds. They turned off the screen saver, since the TV is not OLED.

## Changes after review

- **Loop:** with the last played game first, a short list would always start at its left edge. With
  3 or more games the row now loops.
- **TV turned off:** an option to keep the launcher open was removed, because it could then show up
  on the monitor.
- **Bright art:** white covers made text hard to read, so their backgrounds are darkened more.
- **Second game:** opening one while another is running asks before closing the first.
- **Polling rate:** dropped, since no reliable way to read it was found.

## Changes after the feasibility review

Proposed after `docs/windows-checks.md` was written, and accepted by the user on 2026-12-25:

1. **Battery:** bars without a number for controllers that only report a level.
2. **Xbox button:** holding it does nothing by default. Replaced on the same day, see below.
3. **Sleep and Shut down:** ask for confirmation when a game is running.
4. **Mouse:** minimizes the launcher only on displays that start automatically.
5. **Big Picture:** only Menu + View returns to the launcher.
6. **Closing a game:** a question from the game itself comes to the front.
7. **B while a game opens:** goes to the main screen, and the game takes the screen when ready.

## How it opens, and languages

Asked for by the user on 2026-12-25:

- **Xbox button:** a tap opens the launcher on any display. What it does in each situation was
  proposed as a table and accepted. The hold and its setting were removed, since Windows uses it.
- **Known displays:** the question "monitor or TV?" was dropped. New displays are added to the list,
  and each one has "Start automatically in full screen", off at first.
- **Not chosen:** Menu + View as the main way to open, and opening when the controller connects.
- **Languages:** Spanish was added. The default became the system language instead of English.

## Games without a store

Decided with the user on 2026-12-25 and 2026-12-26:

- **Two ways in:** an automatic search and adding by hand. Name and images are always automatic.
- **Adding by hand:** browsing folders, chosen among three variants. It replaced a folder where the
  user would put shortcuts.
- **One online source:** SteamGridDB, to keep it simple. Searching the Steam store was dropped: it
  found the right game for 19 of 26 names.
- **Search button:** Y in Choose games. The user asked for "an option to search"; reading it as a
  search of the PC, and not of the list, is still to be confirmed.

## Changes after the first checks on the PC

Proposed after running part of `docs/windows-checks.md`, and accepted by the user on 2026-12-28:

1. **Battery:** the user's controller reports none, so it shows only the icon. Percentage and bars
   stay for controllers that report them.
2. **Refresh rate:** the TV goes up to 4K at 60 Hz. 120 Hz is no longer a target.
3. **Steam art:** the larger files are downloaded, instead of using the small local ones.
4. **Games without a store:** the Steam store is searched first, without a key, and SteamGridDB
   became optional. This reverses "One online source", since Steam had both of the user's games.
5. **Search:** game folders come before the Start menu, where the user's games do not appear.
6. **Controller tests:** the user chose to go on without more of them. The Xbox button, the
   disconnection and the drift remain unconfirmed on the real controller.

## During a game

Proposed in the plan of phase 4, and accepted by the user on 2026-12-28:

1. **A game that stays open but answers:** "is still open", with Keep waiting, See the game and
   Force close, instead of only offering to force it. Many games ask "Quit?" in their own picture.
2. **A game that Windows does not allow ending:** a message that offers to go back to it.
3. **Window of Steam while a game opens:** covered for up to 10 s. Leaving it as it was, and always
   covering it, were not chosen.
4. **Game Bar:** Windows no longer opens it with the Xbox button. To undo it, remove
   `UseNexusForGameBarEnabled` from `HKCU:\Software\Microsoft\GameBar`.

## The TV

Proposed in the plan of phase 5, and accepted by the user on 2026-12-28:

1. **Choosing the TV before the Settings screen exists:** a command, `tv-agent displays`.
2. **`--background`:** starts without showing anything, and waits for the TV or a call.
3. **TV gone:** the launcher minimizes at once, and the session only ends after 10 s.
4. **What the user changes by hand wins** when the session is undone.
5. **TV connected with a game open:** only the sound moves until the game ends.
6. **After the mouse,** any button brings the launcher back, except over a program in full screen.

## Other screens

Decided while writing and building phase 6. The user asked for it to be done without stops, and has
not reviewed these yet:

1. **Streaming:** virtual displays are listed, off, so that the launcher can open by itself when the
   PC is streamed. This replaces "Virtual displays are not listed". The user asked how it would
   work with Punktfunk.
2. **Store apps** are not listed, and controllers of PlayStation are not read without Steam.
3. **First use:** Choose games also opens once on PCs that already used the launcher.
4. **Slint:** "Made with Slint" shows at the end of the category System, as its license asks.
5. **Battery:** four levels instead of a percentage, and no time left. Windows gives nothing else.
6. **Covers without art:** the row shows the icon, and Choose games the icon and the name.
7. **Best mode and HDR** act at once when turned on, and in the next session when turned off.
8. **Adding by hand:** the cover of a program outside the folders of games shows only after adding,
   so that no name is sent just by looking. A Steam game added by hand stays with Steam turned off.
9. **Programs that share a folder** are not closed with each other, as Force close ends everything
   else in the folder of a game.

## Sleep, startup and installation

Decided while writing and building phase 7, without stops, and not reviewed by the user yet:

1. **`tv-launcher.exe`,** without a console, is what is installed. `tv-agent.exe` has the commands.
2. **Sleep and shut down** wait until the buttons are released and 1 s more, as letting go of one
   could wake the PC. Only programs that no longer answer are forced to close.
3. **Time asleep** does not count as time played.
4. **After waking up,** the display and its sound are looked for again for a minute.
5. **Start with Windows** is kept only by Windows, so turning it off there shows as off. Installing
   turns it on the first time.
6. **Installing** is a command, `tv-launcher --install`, without an installer. Uninstalling leaves
   the settings.

## Small failures corrected later

Also on 2026-12-28, chosen by the user from the list of what was left:

1. **Sound and HDR** that cannot be undone at once are tried again for a minute. After that, the
   sound stays where Windows put it, and HDR waits for the next time.
2. **A TV that already had the sound** before it was chosen does not count as the desk.
3. **A settings file with an error** is told on the screen.
4. **A change that could not be saved** is tried again every 10 s and when the launcher ends.

## After using it

Asked for on 2026-12-30, after using the installed launcher, and chosen from three drawings each:

1. **Settings:** tabs at the top, changed with LB and RB, in place of the columns. The user did not
   find the other categories by going down. Not chosen: columns that take the focus, and a first
   page with the categories.
2. **Way to the settings:** the hints of the main screen are always there, in place of a button with
   a gear, which was offered first.
3. **Icon:** a white controller on blue.
4. **Tray:** Open, Settings, Choose games, Start with Windows and Quit. A left click opens.
5. **Specs of the PC:** one line with the processor, the graphics card and the memory. The user did
   not want live use or temperature. Not chosen: a list with icons, and a band with titles.
6. **Games that always run as administrator:** the user had that turned off for two games, so that
   Windows no longer asks each time.

Later on the same day, after more use:

1. **Mouse:** it takes the launcher away on every display, and not only on those that start by
   themselves. This replaces the rule of the feasibility review. The mouse does not count while the
   controller is in use, nor before it, if the launcher was opened or restored with the mouse.
2. **Low battery warning:** the option only shows while a controller that reports its battery is
   connected. "Almost empty" counts when it is read twice in a row.
3. **Sounds:** made six times louder and twice as long, and then put back at the request of the
   user.
4. **Closing its window** from Windows is the same as Exit. It used to open again, as after an
   error.
5. **Picture of each display:** resolution, refresh rate and HDR are chosen for each display, on a
   page of its own, in place of the two options for all of them. This also replaces "Best mode and
   HDR act at once". What was turned off there before counts as automatic now. Not chosen: rows in
   the Display tab, and a Video tab with profiles.
6. **New picture:** it is applied with A, and goes back in 10 s without an answer.
7. **Specs of the PC:** three pills with icons, in place of the line. Not chosen: a card with the
   name of the PC, and a band with large numbers.
