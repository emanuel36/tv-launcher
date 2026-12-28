# Technical research

Collected in December 2026 from documentation and source code. **Nothing was run on Windows.**
*[Unverified]* means no primary source was found; *[third party]* means only another project shows
it.

## UI

- **Slint 1.19.1:** GPLv3, royalty-free with attribution, or commercial.
  - Easing, springs, rounded clipping, 2D rotation and scale
    ([docs](https://docs.slint.dev/latest/docs/slint/reference/common/)). No perspective transform.
  - Official wgpu integration behind the `unstable-wgpu-30` feature; the docs advise pinning
    `~1.19`. The repository has a `wgpu_texture` example.
  - Images are sampled linearly, without mipmaps: resize art when importing it, or it shimmers.
  - Live blur is expensive; blur backgrounds ahead of time.
  - No gamepad events ([issue](https://github.com/slint-ui/slint/issues/12854)).
- **Tauri 2.13.1:** all of CSS, including perspective. WebView2 runs several processes
  ([performance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)).
  Gamepad focus bugs reported *[third party]*.
- **Bevy 0.20.1:** real 3D; renders continuously by default.
- **Others:** iced 0.14.0, egui 0.38.1 and raw wgpu 31.0.1 need more custom work for this UI.

## Controllers

- **XInput battery:** four levels, wireless only, no charging state
  ([docs](https://learn.microsoft.com/en-us/windows/win32/api/xinput/ns-xinput-xinput_battery_information)).
- **Windows.Gaming.Input:** `TryGetBatteryReport`, `IsWireless` and `DisplayName`
  ([docs](https://learn.microsoft.com/en-us/uwp/api/windows.gaming.input.rawgamecontroller)). Real
  precision on Xbox controllers is disputed *[third party]*. Input needs a focused window.
- **GameInput:** `GetBatteryState` was removed after v0.
- **DualSense through SDL:** 10% steps plus charging. Over Bluetooth, enhanced reports can break
  DirectInput in other apps until the controller restarts; check
  `SDL_HINT_JOYSTICK_ENHANCED_REPORTS`.
- **DualShock 4 battery:** not checked.
- **Bluetooth or USB adapter:** no direct API found; the device path may tell *[unverified]*.
- **SDL:** stay on 3.4 (`sdl3` crate). 3.6 drops the Windows.Gaming.Input driver. With a Slint
  window, SDL keeps delivering input during games, so the launcher must ignore it.
- **Xbox button:** readable through the undocumented XInput ordinal 100, or GameInput v4. Windows
  still opens Game Bar, and a long press opens Task View ([support
  page](https://support.microsoft.com/en-us/servicing/os/windows/docs/2025/10/windows-gaming-full-screen-experience)).
- **Steam Input:** may duplicate input or take the Xbox button *[third party]*.

## Displays

- **Identity:** `QueryDisplayConfig` and `DISPLAYCONFIG_TARGET_DEVICE_NAME` give the name, EDID ids,
  connector and device path; the EDID ids need `edidIdsValid`
  ([docs](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/ns-wingdi-displayconfig_target_device_name)).
- **Changes:** `WM_DISPLAYCHANGE` does not reach message-only windows; use a hidden top-level one
  ([docs](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features)). Add
  `CM_Register_Notification` with `GUID_DEVINTERFACE_MONITOR`, wait for it to settle, query again.
- **At sign-in:** expect no event for a TV that is already connected; query once.
- **TV off but plugged in:** may still look connected, depending on the model *[third party]*.
- **Autostart:** the user's Run key. A service cannot show UI
  ([docs](https://learn.microsoft.com/en-us/windows/win32/services/interactive-services)).

## Games

- **Steam library:** `libraryfolders.vdf`, then `steamapps/appmanifest_*.acf`. Keep fully installed
  entries and skip 228980. Crate: `steamlocate` 2.1.1.
- **Opening:** `steam.exe -silent steam://rungameid/<id>`.
- **Steam art** *[third party]*: `appcache/librarycache/<appid>/`, with `library_600x900.jpg` and
  `library_hero.jpg`, sometimes in a hashed subfolder and as `library_capsule.jpg`. Some games have
  no separate logo.
- **SteamGridDB:** API v2 needs a personal key
  ([spec](https://www.steamgriddb.com/static/openapi.yml)).
  - **[Terms](https://www.steamgriddb.com/terms)** (effective 2019-07-31, read in December 2026):
    personal, non-commercial use, and an account cannot be shared, so the key cannot ship with the
    program. They also prohibit "automated use", although the site itself offers the API.
  - **Names tested:** with an exact match after cleaning, 18 of 24 were identified and none wrongly.
    Not found: short names (`RDR2`, `GTA5`, `bg3`, `witcher3`), `Launcher` and EA SPORTS FC 27,
    which was missing from the search. The first result is not always the right game.
  - **Images checked for 5 games:** all had a 600x900 cover, a background of 1920x620 or 3840x1240
    and an official logo.
- **Larger Steam art:** `IStoreBrowseService/GetItems`, without a key, listed
  `library_capsule_2x` and `library_hero_2x` for every game queried. One cover was measured:
  600x900.
- **End of a game:** the Steam registry values can lag or go stale *[third party]*. Playnite
  ([source](https://github.com/JosefNemec/PlayniteExtensions)) watches the install folder's
  processes. Job objects only suit programs the launcher starts itself.
- **Coming back:** `SetForegroundWindow` only works under listed conditions
  ([docs](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)).
  Whether gamepad input counts is unverified.

## Extras

- **Sound output:** the undocumented `IPolicyConfig`; may break.
- **HDR:** `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE`, barely documented.
- **Refresh rate:** `ChangeDisplaySettingsEx`; `CDS_FULLSCREEN` makes it temporary. Windows undoes
  it by itself when the program ends, even if it crashes *(measured here)*.
- **Sound of a display:** both have the same `PKEY_Device_ContainerId` *(measured here)*.
- **Screen on:** Windows does not count the controller. `SetThreadExecutionState` with
  `ES_DISPLAY_REQUIRED` starts its countdown again *(measured here)*.
- **Sleep:** `SetSuspendState`.
