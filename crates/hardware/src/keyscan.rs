//! Debug-only: prints every keystroke and every vendor HID input report, to discover
//! what a key sends. Run with --key-scan; stops after 60 s.
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let what = match w.0 as u32 { WM_KEYDOWN | WM_SYSKEYDOWN => "down", _ => "up" };
        println!("[kbd] {what} vk={:#04x} scan={:#04x} flags={:#x}", k.vkCode, k.scanCode, k.flags.0);
    }
    CallNextHookEx(None, code, w, l)
}

pub fn run() {
    let api = hidapi::HidApi::new().expect("hid");
    for d in api.device_list().filter(|d| d.vendor_id() == 0x0B05) {
        println!("[hid] {:#06x} page={:#06x} usage={:#06x} if={}", d.product_id(), d.usage_page(), d.usage(), d.interface_number());
        let Ok(dev) = d.open_device(&api) else { continue };
        let page = d.usage_page();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            loop {
                if let Ok(n) = dev.read(&mut buf) {
                    if n > 0 {
                        println!("[hid {page:#06x}] {:02x?}", &buf[..n.min(12)]);
                    }
                }
            }
        });
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(60));
        std::process::exit(0);
    });
    unsafe {
        let _h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).expect("hook");
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    }
}
