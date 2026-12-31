//! What the PC has, for the main screen.

use tv_core::specs::names;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
use windows::core::w;

/// The processor, the graphics card and the memory. Asks Windows, which takes a moment.
pub fn read() -> [String; 3] {
    let name = |name: Option<String>| name.unwrap_or_default();
    names(&name(processor()), &name(graphics()), memory())
}

fn processor() -> Option<String> {
    let mut buffer = [0u16; 128];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS).then(|| until_zero(&buffer))
}

/// The card with the most memory of its own, as a processor may have a small one inside.
fn graphics() -> Option<String> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let adapters = (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok());
    let cards = adapters.filter_map(|adapter| unsafe { adapter.GetDesc1() }.ok());
    let is_real = |it: &DXGI_ADAPTER_DESC1| it.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0;
    let best = cards
        .filter(is_real)
        .max_by_key(|it| it.DedicatedVideoMemory)?;
    Some(until_zero(&best.Description))
}

/// In GB, or 0 if it is not known.
fn memory() -> u64 {
    let mut kilobytes = 0;
    let known = unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) };
    known.map_or(0, |()| kilobytes / 1024 / 1024)
}

fn until_zero(text: &[u16]) -> String {
    let text = text.split(|unit| *unit == 0).next().unwrap_or_default();
    String::from_utf16_lossy(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_pc() {
        let specs = read();
        println!("{specs:?}");
        assert!(specs.iter().all(|it| !it.is_empty()), "{specs:?}");
        assert!(specs[2].ends_with(" GB"), "{specs:?}");
    }
}
