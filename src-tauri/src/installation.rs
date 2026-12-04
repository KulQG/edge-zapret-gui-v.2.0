//! Fixed installer entry point and read-only access to the installed options.
use serde::Serialize;
use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::{
        LibraryLoader::{
            SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_APPLICATION_DIR,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        },
        Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_SUBKEY_WOW6464KEY},
    },
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallationOptions {
    pub(crate) video_background: bool,
    pub(crate) warp_strategies: bool,
}

pub(crate) fn options() -> InstallationOptions {
    let key: Vec<u16> = "Software\\ZapretGui\\Installer\0".encode_utf16().collect();
    let value: Vec<u16> = "Options\0".encode_utf16().collect();
    let mut flags = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            (&mut flags as *mut u32).cast(),
            &mut size,
        )
    };
    if result != ERROR_SUCCESS {
        flags = 0;
    }
    InstallationOptions {
        video_background: flags & 1 != 0,
        warp_strategies: flags & 2 != 0,
    }
}

fn show_error(message: &str) {
    let title: Vec<u16> = "ZAPRET — ошибка установки\0".encode_utf16().collect();
    let message: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn initialize_windows() -> bool {
    // Elevated helpers must not load DLLs from a caller-controlled working directory.
    if unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)
    } == 0
    {
        show_error("Windows не смогла включить безопасную загрузку библиотек. Требуется Windows 10 или 11 x64.");
        return false;
    }
    true
}

pub fn prepare_installed_storage() -> i32 {
    let result = crate::service_helper::verify_installed_app()
        .and_then(|_| crate::storage_security::prepare_engine_storage());
    match result {
        Ok(_) => 0,
        Err(error) => {
            show_error(&format!(
                "{}\n{}\n{}",
                error.message,
                error.action,
                error.detail.unwrap_or_default()
            ));
            1
        }
    }
}
