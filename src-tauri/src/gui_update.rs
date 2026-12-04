//! Check and download the unsigned GUI installer. Windows Explorer hands it
//! off to the user for a normal interactive NSIS upgrade.

use crate::{config::DataPaths, error::AppError, upstream};
use serde::Serialize;
use std::fs;
use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
use std::path::Path;
use std::ptr::null;
use std::sync::Mutex;
use windows_sys::Win32::{
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
    UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
};

static DOWNLOAD: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GuiUpdateOffer {
    pub(crate) version: String,
    pub(crate) sha256: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DownloadedInstaller {
    path: String,
    explorer_opened: bool,
}

pub(crate) fn check() -> Result<Option<GuiUpdateOffer>, AppError> {
    Ok(
        upstream::latest_gui_release()?.map(|release| GuiUpdateOffer {
            sha256: release.sha256().to_owned(),
            version: release.version,
        }),
    )
}

pub(crate) fn download(offer: GuiUpdateOffer) -> Result<DownloadedInstaller, AppError> {
    let _guard = DOWNLOAD.try_lock().map_err(|_| {
        AppError::new(
            "gui_update_busy",
            "Загрузка обновления GUI уже выполняется.",
            "Дождитесь завершения загрузки.",
        )
    })?;
    let release = upstream::latest_gui_release()?
        .filter(|release| release.version == offer.version && release.sha256() == offer.sha256)
        .ok_or_else(|| {
            AppError::new(
                "gui_update_offer_changed",
                "Файл или версия релиза изменились после проверки.",
                "Проверьте обновления GUI ещё раз.",
            )
        })?;

    let paths = DataPaths::discover()?;
    let app_data = paths.config_dir.parent().ok_or_else(storage_error)?;
    let downloads = app_data.join("gui-updates");
    ensure_plain_directory(app_data)?;
    ensure_plain_directory(&downloads)?;
    let folder = downloads.join(crate::service_helper::new_pipe_id()?);
    fs::create_dir(&folder).map_err(|_| storage_error())?;
    let staged = folder.join("installer.download");
    let path = folder.join(format!("ZAPRET-GUI-{}-x64-setup.exe", release.version));
    let result = (|| {
        upstream::download_gui_release(release, &staged, &folder)?;
        // Preserve Windows' download-origin handling for the unsigned installer.
        fs::write(
            folder.join("installer.download:Zone.Identifier"),
            b"[ZoneTransfer]\r\nZoneId=3\r\n",
        )
        .and_then(|()| fs::rename(&staged, &path))
        .map_err(|_| storage_error())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&staged);
        let _ = fs::remove_dir(&folder);
        return Err(error);
    }

    Ok(DownloadedInstaller {
        explorer_opened: reveal_in_explorer(&path),
        path: path.to_string_lossy().into_owned(),
    })
}

fn ensure_plain_directory(path: &Path) -> Result<(), AppError> {
    match fs::create_dir(path) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(storage_error()),
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| storage_error())?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(storage_error());
    }
    Ok(())
}

fn reveal_in_explorer(path: &Path) -> bool {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // ILCreateFromPathW accepts paths up to MAX_PATH, including the terminator.
    if path.len() > 260 {
        return false;
    }
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return false;
        }
        let item = ILCreateFromPathW(path.as_ptr());
        let opened = if item.is_null() {
            false
        } else {
            let result = SHOpenFolderAndSelectItems(item, 0, null(), 0) >= 0;
            ILFree(item);
            result
        };
        CoUninitialize();
        opened
    }
}

fn storage_error() -> AppError {
    AppError::new(
        "gui_update_storage_failed",
        "Не удалось подготовить файл установки GUI.",
        "Проверьте доступ и свободное место в папке данных приложения.",
    )
}
