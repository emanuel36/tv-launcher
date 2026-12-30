# Tray, icon, settings tabs and PC specs

What the user asked for after using the installed launcher, with the options they chose on
2026-12-30 from drawings.

## Why

- The settings seemed to have only the first category: the others were reached by going past its
  last row, which nobody finds.
- Nothing on the main screen told where the settings are, as the hints only showed after 3 s.
- Without a controller in hand there was no way to the launcher but the Start menu, and its windows
  had the generic icon of Windows.
- The user wants to see what the PC has while choosing a game.

## What changes

- **Icon:** a white controller on a blue rounded square (`#185FA5`), in both programs, the taskbar,
  the tray and the shortcut.
- **Tray:** a left click opens the launcher. A right click shows Open, Settings, Choose games, Start
  with Windows (with a check) and Quit, in the language of the launcher. Quit ends the agent, so the
  Xbox button does nothing until the launcher is opened again.
- **Settings:** the categories are tabs at the top. LB and RB change them. Up from the first row
  goes to the tabs, where left and right change them too, and down or A returns to the rows. Down
  stops at the last row of the category.
- **Hints of the main screen:** always there. They are how the settings are found, so there is no
  button of a gear.
- **Specs:** one line next to the clock of the main screen, such as
  `Ryzen 3 3300X · GTX 1660 SUPER · 16 GB`. It is read once when the interface opens, and gives its
  place to a warning.

## Not included

Live use or temperature, a shortcut on the desktop, mouse control of the screens, and dark menus in
the tray, which Windows only gives through calls without documentation.

## Approaches

- **Tray in the agent (chosen):** it is always running, and already opens and ends everything. In
  the interface it would go away with it.
- **Specs read by the interface (chosen):** nothing else needs them, so no message is added. Reading
  them in the agent would only add a trip.
- **Icon through `winresource` (chosen):** a build dependency that calls the resource compiler of
  the tools that Rust already needs here. Writing the resource by hand saves the dependency, but is
  code to keep.

## Limits

- Windows 11 puts new icons of the tray behind the arrow. Only the user can bring it out.
- With several graphics cards, the line names the one with the most memory of its own. Adapters of
  software and virtual displays have none.
