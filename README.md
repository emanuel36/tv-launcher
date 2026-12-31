# TV Launcher

A fullscreen game launcher for Windows, made for the couch. Tap the Xbox button and your games are
there, ready for the gamepad. It can also open by itself on the TV, and never does so on your desk
monitor unless you ask.

> **Status:** the first version works and is in use on a PC with a real controller. Opening by
> itself on a TV and PlayStation controllers are only tested in simulation so far. There is no
> download: build it yourself, as below. Most images come from the prototype.

![Main screen with the selected game in the center](docs/images/home.jpg)

## What it does

- **Opens with the Xbox button.** You choose the displays where it also starts by itself.
- **Puts one game in the center.** The others stay visible around it, whether you have two or forty.
- **Finds games outside Steam too,** with their name and art filled in from the Steam store.
- **Works entirely with a gamepad:** Xbox controllers and those that work as one, DualShock 4 and
  DualSense.
- **Works with streaming:** the display of a streaming program can also open the launcher. Its
  picture and sound are left to that program.
- **Stays in the tray,** with a menu to open it, go to the settings or end it.
- **Makes way for the mouse:** moving it minimizes the launcher, and any button brings it back.
- **Shows controller stats:** stick drift, time in use and, when the controller tells it,
  battery.
- **Shows the specs of the PC:** processor, graphics card and memory, on the main screen.
- **Gets the TV ready:** sound output, best refresh rate and HDR, then puts everything back.
  Resolution, refresh rate and HDR can also be chosen for each display.
- **Comes back when you stop playing,** on the same game.
- **Speaks English, Portuguese and Spanish,** following your Windows language.

## Screens

| Choose games | Controller |
|---|---|
| ![Grid of covers to pick from](docs/images/choose-games.jpg) | ![Card with battery and connection](docs/images/controller.jpg) |
| Pick from Steam, search the PC or add a game by hand. | One button shows the details. |

| Settings | Opening a game |
|---|---|
| ![Settings with their categories as tabs](docs/images/settings.jpg) | ![Game art filling the screen](docs/images/launching.jpg) |
| Everything can be changed from the couch. | The art fills the screen until the game appears. |

![Menu shown when returning to the launcher with a game running](docs/images/paused.jpg)

Go back to the launcher in the middle of a game to resume it, close it or see the others.

## Controls

| Button | Action |
|---|---|
| D-pad or left stick | Change game |
| A | Play |
| B | Sleep, shut down or exit |
| X | Hide the game |
| Menu | Settings, where LB and RB change the category |
| View | Controller details |
| Xbox or PS | Open the launcher, or go back to it during a game |
| Menu + View for 1 second | The same, when the Xbox button is taken |

On a PlayStation controller, A, B, X and Y are cross, circle, square and triangle, Menu is Options
and View is Share or Create.

## Build and install

On Windows 11, with [Rust](https://rustup.rs) and the C++ build tools of Visual Studio:

```powershell
git clone https://github.com/emanuel36/tv-launcher C:\tv
cd C:\tv
$env:CARGO_TARGET_DIR = 'C:\tv-build'
cargo build --release
C:\tv-build\release\tv-launcher.exe --install
```

It goes to `%LOCALAPPDATA%\Programs\TV Launcher`, gets a shortcut in the Start menu and starts with
Windows, which the settings can turn off. Windows puts new icons of the tray behind the arrow next to
the clock: drag it out to keep it in sight. Doing it again updates it. To remove it, use
`--uninstall` in place of `--install`; your settings stay in `%APPDATA%\tv-launcher`.

In Steam, under Settings, Controller, Show Advanced Settings, turn off "Guide button focuses Steam"
so that the Xbox button opens the launcher.

To open the launcher by itself on a TV, connect it once, and then turn on "Open by itself on this
display" in the settings, under Display. The same goes for the display of a streaming program.

## Try the prototype

Download
[prototype.html](https://github.com/emanuel36/tv-launcher/blob/main/docs/mockups/prototype.html)
and open it in a browser. It covers all the screens, takes a mouse, a gamepad or the keyboard, and
comes in the three languages. The covers need an internet connection.

## What's in this repository

| Path | Content |
|---|---|
| `crates` | The launcher: logic, agent and interface |
| `docs/mockups` | Interactive prototype |
| `docs/images` | Images used on this page |
| `docs/superpowers/specs` | Full design |
| `docs/windows-checks.md` | What was tested on Windows, and what is left |
| `docs/research.md` | Technical research and sources |
| `docs/decisions.md` | What was decided and why |

Game names, covers and logos belong to their owners and appear only as examples.
