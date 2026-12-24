# TV Launcher

A fullscreen game launcher for Windows, made for the couch. Turn on the PC connected to the TV and
your games are there, ready for the gamepad. On your desk monitor, it stays out of the way.

> **Status:** the design and an interactive prototype are ready. There is no app to install yet.
> The images below come from the prototype.

![Main screen with the selected game in the center](docs/images/home.jpg)

## What it does

- **Opens only on the TV.** It asks once whether each display is a monitor or a TV.
- **Puts one game in the center.** The others stay visible around it, whether you have two or forty.
- **Works entirely with a gamepad,** Xbox or PlayStation.
- **Shows controller stats:** battery, connection, estimated time left and stick drift.
- **Gets the TV ready:** sound output, best refresh rate and HDR, then puts everything back.
- **Comes back when you stop playing,** on the same game.
- **Speaks English and Portuguese.**

## Screens

| Choose games | Controller |
|---|---|
| ![Grid of covers to pick from](docs/images/choose-games.jpg) | ![Card with battery and connection](docs/images/controller.jpg) |
| Pick from Steam and the programs on your PC. | One button shows the details. |

| Settings | Opening a game |
|---|---|
| ![Settings in two columns](docs/images/settings.jpg) | ![Game art filling the screen](docs/images/launching.jpg) |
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
| Menu | Settings |
| View | Controller details |
| Menu + View for 1 second | Back to the launcher during a game |

## Try the prototype

Download
[prototype.html](https://github.com/emanuel36/tv-launcher/blob/main/docs/mockups/prototype.html)
and open it in a browser. It covers all the screens, takes a gamepad or the keyboard, and switches
between English and Portuguese. The covers need an internet connection.

## What's in this repository

| Path | Content |
|---|---|
| `docs/mockups` | Interactive prototype |
| `docs/images` | Images used on this page |
| `docs/superpowers/specs` | Full design |
| `docs/research.md` | Technical research and sources |
| `docs/decisions.md` | What was decided and why |

Game names, covers and logos belong to their owners and appear only as examples.
