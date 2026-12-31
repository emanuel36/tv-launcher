//! Asks Windows about the displays, and changes their mode and HDR.

use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::displays::{Abilities, Display, Mode, id};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_ADAPTER_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_PREFERRED_MODE, DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{
    E_FAIL, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID, WIN32_ERROR,
};
use windows::Win32::Graphics::Gdi::{
    CDS_FULLSCREEN, CDS_TEST, CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_DISPLAYFREQUENCY, DM_INTERLACED, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
    ENUM_DISPLAY_SETTINGS_MODE, ENUM_REGISTRY_SETTINGS, EnumDisplaySettingsW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::core::{Error, GUID, HSTRING, PCWSTR, PWSTR, Result};

/// Where Windows keeps the monitors that were ever connected.
const MONITORS: &str = r"SYSTEM\CurrentControlSet\Enum\DISPLAY";
/// Connector of a display that no cable goes to.
const INDIRECT_VIRTUAL: i32 = 17;
/// How long a display may take to turn HDR on or off.
const HDR_TIME: Duration = Duration::from_secs(3);

/// Not in the crate: `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2` and `DISPLAYCONFIG_SET_HDR_STATE`,
/// from `wingdi.h` 10.0.26100. Windows has them since 11 24H2.
const GET_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);
const SET_HDR_STATE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(16);

#[repr(C)]
#[derive(Default)]
struct ColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: i32,
    bits_per_channel: u32,
    active_mode: i32,
}

impl ColorInfo2 {
    const HAS_HDR: u32 = 1 << 4;
    const HDR_ON: u32 = 1 << 5;
}

#[repr(C)]
#[derive(Default)]
struct SetHdrState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    enable: u32,
}

/// A connected display, with what Windows needs to find it. The path has its serial number, so it
/// never goes to a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub display: Display,
    path: String,
    /// Its name in the older calls, such as `\\.\DISPLAY1`.
    gdi: HSTRING,
    adapter: LUID,
    target: u32,
}

/// The displays in use now.
pub fn active() -> Result<Vec<Screen>> {
    let (mut paths, mut modes) = (Vec::new(), Vec::new());
    loop {
        let (mut path_count, mut mode_count) = (0, 0);
        unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
                .ok()?;
            paths.resize(path_count as usize, DISPLAYCONFIG_PATH_INFO::default());
            modes.resize(mode_count as usize, DISPLAYCONFIG_MODE_INFO::default());
            let result = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            );
            // One more was connected between the two calls.
            if result == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            result.ok()?;
        }
        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        break;
    }
    Ok(paths
        .iter()
        .filter_map(|path| screen(path, &modes))
        .collect())
}

fn screen(path: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> Option<Screen> {
    let (adapter, target) = (path.targetInfo.adapterId, path.targetInfo.id);
    let about: DISPLAYCONFIG_TARGET_DEVICE_NAME = ask(adapter, target)?;
    let source: DISPLAYCONFIG_SOURCE_DEVICE_NAME =
        ask(path.sourceInfo.adapterId, path.sourceInfo.id)?;
    // Without it, the connector still tells most virtual displays.
    let card: DISPLAYCONFIG_ADAPTER_NAME = ask(adapter, 0).unwrap_or_default();
    let is_virtual = about.outputTechnology.0 == INDIRECT_VIRTUAL
        || text(&card.adapterDevicePath).starts_with(r"\\?\ROOT#");
    let name = text(&about.monitorFriendlyDeviceName);
    let id = id(about.edidManufactureId, about.edidProductCodeId, &name);
    let place = modes.get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize);
    let place = place.map(|mode| unsafe { mode.Anonymous.sourceMode.position });
    let mut screen = Screen {
        display: Display {
            // Some displays have no name.
            name: if name.is_empty() { id.clone() } else { name },
            id,
            position: place.map_or((0, 0), |place| (place.x, place.y)),
            is_virtual,
            can: Abilities::default(),
        },
        path: text(&about.monitorDevicePath),
        gdi: HSTRING::from(text(&source.viewGdiDeviceName)),
        adapter,
        target,
    };
    screen.display.can = screen.abilities();
    Some(screen)
}

impl Screen {
    /// What Windows gives to everything that belongs to the same device, such as its sound.
    pub fn container(&self) -> Option<GUID> {
        // `\\?\DISPLAY#<model>#<unit>#{...}`
        let mut parts = self.path.split('#').skip(1);
        let key = format!(r"{MONITORS}\{}\{}", parts.next()?, parts.next()?);
        guid(&registry_text(&key, "ContainerID")?)
    }

    fn abilities(&self) -> Abilities {
        let id = self.display.id.clone();
        // The program that streams it takes care of its picture.
        if self.display.is_virtual {
            return Abilities {
                id,
                ..Abilities::default()
            };
        }
        let own = self.settings(ENUM_REGISTRY_SETTINGS).as_ref().map(simple);
        let now = self.mode().or(own).unwrap_or_default();
        let native = ask::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>(self.adapter, self.target);
        let own = own.unwrap_or(now);
        Abilities {
            id,
            modes: self.modes(),
            native: native.map_or((own.width, own.height), |it| (it.width, it.height)),
            own,
            now,
            hdr: self.hdr(),
        }
    }

    fn modes(&self) -> Vec<Mode> {
        let listed = (0..).map_while(|index| self.settings(ENUM_DISPLAY_SETTINGS_MODE(index)));
        listed
            .filter(|mode| mode.dmBitsPerPel == 32)
            .filter(|mode| unsafe { mode.Anonymous2.dmDisplayFlags } & DM_INTERLACED.0 == 0)
            .map(|mode| simple(&mode))
            .collect()
    }

    pub fn mode(&self) -> Option<Mode> {
        self.settings(ENUM_CURRENT_SETTINGS).as_ref().map(simple)
    }

    /// Changes the mode and returns whether it was another one. Windows goes back to the one that
    /// the user chose with `restore_modes`, or by itself if this program ends.
    pub fn set_mode(&self, mode: Mode) -> Result<bool> {
        if self.mode() == Some(mode) {
            return Ok(false);
        }
        let wanted = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
            dmPelsWidth: mode.width,
            dmPelsHeight: mode.height,
            dmDisplayFrequency: mode.hz,
            ..Default::default()
        };
        change(&self.gdi, Some(&wanted), CDS_TEST)?;
        change(&self.gdi, Some(&wanted), CDS_FULLSCREEN)?;
        Ok(true)
    }

    fn settings(&self, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let found = unsafe { EnumDisplaySettingsW(&self.gdi, which, &mut mode) };
        found.as_bool().then_some(mode)
    }

    /// Whether HDR is on, or `None` if the display does not have it.
    pub fn hdr(&self) -> Option<bool> {
        if let Some(color) = ask::<ColorInfo2>(self.adapter, self.target) {
            let has = |flag| color.flags & flag != 0;
            return has(ColorInfo2::HAS_HDR).then(|| has(ColorInfo2::HDR_ON));
        }
        let color: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = ask(self.adapter, self.target)?;
        let flags = unsafe { color.Anonymous.value };
        (flags & 1 != 0).then_some(flags & 2 != 0)
    }

    /// Turns HDR on or off, and waits until Windows confirms it.
    pub fn set_hdr(&self, on: bool) -> Result<()> {
        let state = SetHdrState {
            enable: on.into(),
            ..Default::default()
        };
        if tell(self.adapter, self.target, state).is_err() {
            let mut state = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
            state.Anonymous.value = on.into();
            tell(self.adapter, self.target, state)?;
        }
        let start = Instant::now();
        while self.hdr() != Some(on) {
            if start.elapsed() > HDR_TIME {
                return Err(Error::new(E_FAIL, "HDR did not change"));
            }
            sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

/// Gives every display the mode that the user chose in Windows.
pub fn restore_modes() -> Result<()> {
    check(unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) }.0)
}

/// Ids and names of the monitors that Windows remembers, connected or not. It has no virtual ones
/// while they are off.
pub fn remembered() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for model in subkeys(MONITORS) {
        for unit in subkeys(&format!(r"{MONITORS}\{model}")) {
            let kept = registry_text(&format!(r"{MONITORS}\{model}\{unit}"), "FriendlyName");
            let Some(name) = kept.as_deref().and_then(name_inside) else {
                continue;
            };
            let monitor = (format!("{model} {name}"), name.to_owned());
            if !found.contains(&monitor) {
                found.push(monitor);
            }
        }
    }
    found
}

/// The name of a monitor inside the text that Windows keeps, which ends with `;(<name>)`.
fn name_inside(kept: &str) -> Option<&str> {
    kept.rsplit_once(";(")?.1.strip_suffix(')')
}

fn change(gdi: &HSTRING, mode: Option<&DEVMODEW>, how: CDS_TYPE) -> Result<()> {
    let mode = mode.map(|mode| mode as *const _);
    check(unsafe { ChangeDisplaySettingsExW(gdi, mode, None, how, None) }.0)
}

fn check(code: i32) -> Result<()> {
    match code {
        code if code == DISP_CHANGE_SUCCESSFUL.0 => Ok(()),
        code => Err(Error::new(
            E_FAIL,
            format!("the mode did not change: {code}"),
        )),
    }
}

fn simple(mode: &DEVMODEW) -> Mode {
    Mode {
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        hz: mode.dmDisplayFrequency,
    }
}

/// What Windows is asked or told about a display.
///
/// # Safety
///
/// It has the layout of C and starts with a `DISPLAYCONFIG_DEVICE_INFO_HEADER`.
unsafe trait Info: Default {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE;
}

unsafe impl Info for DISPLAYCONFIG_TARGET_DEVICE_NAME {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
}
unsafe impl Info for DISPLAYCONFIG_SOURCE_DEVICE_NAME {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
}
unsafe impl Info for DISPLAYCONFIG_ADAPTER_NAME {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME;
}
unsafe impl Info for DISPLAYCONFIG_TARGET_PREFERRED_MODE {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE =
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE;
}
unsafe impl Info for ColorInfo2 {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = GET_COLOR_INFO_2;
}
unsafe impl Info for DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
}
unsafe impl Info for SetHdrState {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = SET_HDR_STATE;
}
unsafe impl Info for DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
    const TYPE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
}

/// Fills the header, and returns where it is.
fn address<T: Info>(info: &mut T, adapter: LUID, id: u32) -> *mut DISPLAYCONFIG_DEVICE_INFO_HEADER {
    let header: *mut DISPLAYCONFIG_DEVICE_INFO_HEADER = (info as *mut T).cast();
    let content = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: T::TYPE,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    };
    // Every `Info` starts with it.
    unsafe { header.write(content) };
    header
}

fn ask<T: Info>(adapter: LUID, id: u32) -> Option<T> {
    let mut info = T::default();
    let header = address(&mut info, adapter, id);
    (unsafe { DisplayConfigGetDeviceInfo(header) } == 0).then_some(info)
}

fn tell<T: Info>(adapter: LUID, id: u32, mut info: T) -> Result<()> {
    let header = address(&mut info, adapter, id);
    WIN32_ERROR(unsafe { DisplayConfigSetDeviceInfo(header) } as u32).ok()
}

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

fn guid(text: &str) -> Option<GUID> {
    let digits = text.trim_matches(['{', '}']).replace('-', "");
    let is_whole = digits.len() == 32;
    let number = u128::from_str_radix(&digits, 16).ok()?;
    is_whole.then(|| GUID::from_u128(number))
}

fn registry_text(key: &str, value: &str) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS).then(|| text(&buffer))
}

fn subkeys(key: &str) -> Vec<String> {
    let mut opened = HKEY::default();
    let path = HSTRING::from(key);
    let result = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &path, None, KEY_READ, &mut opened) };
    if result != ERROR_SUCCESS {
        return Vec::new();
    }
    let names = (0..).map_while(|index| {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        let result = unsafe {
            let name = Some(PWSTR(name.as_mut_ptr()));
            RegEnumKeyExW(opened, index, name, &mut length, None, None, None, None)
        };
        (result == ERROR_SUCCESS).then(|| text(&name))
    });
    let names = names.collect();
    let _ = unsafe { RegCloseKey(opened) };
    names
}
#[cfg(test)]
mod tests {
    use tv_core::displays::Picture;

    use super::*;

    /// Runs on the real displays, and only reads.
    #[test]
    fn lists_the_display_of_this_pc() {
        let screens = active().unwrap();
        for screen in screens.iter().filter(|it| !it.display.is_virtual) {
            assert!(!screen.display.name.is_empty());
            assert!(screen.container().is_some(), "{}", screen.display.id);
            assert!(remembered().iter().any(|(id, _)| *id == screen.display.id));
            let can = &screen.display.can;
            for is_auto in [true, false] {
                let mode = can.mode_for(&Picture::default(), is_auto);
                assert!(can.modes.contains(&mode), "{mode:?}");
            }
            assert!(can.sizes().contains(&can.native));
            assert!(!can.rates(can.native).is_empty());
        }
    }

    #[test]
    fn the_layouts_match_the_sdk() {
        assert_eq!(size_of::<ColorInfo2>(), 36);
        assert_eq!(size_of::<SetHdrState>(), 24);
    }

    #[test]
    fn reads_the_name_that_windows_keeps() {
        let kept = r"@System32\drivers\dxgkrnl.sys,#303;Generic Monitor (%1);(LG TV SSCR2)";
        assert_eq!(name_inside(kept), Some("LG TV SSCR2"));
        assert_eq!(name_inside(r"@System32\a.sys,#300;Generic Monitor"), None);
    }

    #[test]
    fn reads_an_id_in_text() {
        let text = "{00000000-0000-0000-ffff-ffffffffffff}";
        let id = GUID::from_u128(0xffff_ffff_ffff_ffff);
        assert_eq!(guid(text), Some(id));
        assert_eq!(guid("{1234}"), None);
    }
}
