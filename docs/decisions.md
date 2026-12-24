# Decisions

History of the design conversation, all on 2026-12-24.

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
- **Languages:** the launcher supports English and Portuguese. The repository is in English only.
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
