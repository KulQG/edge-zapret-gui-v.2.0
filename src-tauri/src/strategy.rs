//! Discover official top-level strategy BAT files without interpreting their contents.
//!
//! The caller must supply a verified managed release root. Strategy IDs are
//! filenames without the `.bat` extension, never paths or shell commands.

use crate::error::AppError;
use serde::Serialize;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_STRATEGY_BYTES: u64 = 1024 * 1024;
const LEGACY_EXECUTABLE: &str = "winws.exe";
const ENGINE_EXECUTABLES: [&str; 2] = [LEGACY_EXECUTABLE, "winws2.exe"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategySummary {
    pub id: String,
    pub display_name: String,
    pub source_file: String,
    /// `unknown` means the release has no readable `.service/version.txt`.
    pub release: String,
    pub supported: bool,
    pub unsupported_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LaunchPlan {
    pub warp: bool,
    pub strategy_id: String,
    /// Canonical official BAT path. The BAT runner uses this field.
    pub batch_path: PathBuf,
    /// Canonical managed winws path used to identify the BAT's child process.
    pub executable_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct DiscoveredStrategy {
    pub summary: StrategySummary,
    pub launch_plan: Option<LaunchPlan>,
}

impl LaunchPlan {
    pub(crate) fn supports_warp(&self) -> bool {
        fs::read_to_string(&self.batch_path).is_ok_and(|source| self.warp_batch(&source).is_ok())
    }

    pub(crate) fn warp_batch(&self, source: &str) -> Result<String, AppError> {
        let legacy = self
            .executable_path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(LEGACY_EXECUTABLE));
        warp_batch(source, legacy)
    }
}

impl DiscoveredStrategy {
    pub(crate) fn plan_for_id(&self, id: &str) -> Option<&LaunchPlan> {
        let plan = self.launch_plan.as_ref()?;
        if let Some(base_id) = id.strip_suffix(WARP_SUFFIX) {
            return (self.summary.id == base_id && plan.supports_warp()).then_some(plan);
        }
        (self.summary.id == id).then_some(plan)
    }
}

/// Enumerate top-level `general*.bat` files from a verified official release.
///
/// A candidate is checked for a safe filename, regular file, canonical
/// containment, and the managed engine executable. Its BAT content and optional
/// release features are intentionally left to the official BAT.
pub fn discover_strategies(engine_root: &Path) -> Result<Vec<DiscoveredStrategy>, AppError> {
    let root = canonical_root(engine_root)?;
    let release = release_label(&root);
    let executable = engine_executable(&root);
    let entries = fs::read_dir(&root).map_err(|error| {
        AppError::diagnostics().with_detail(format!("Не удалось прочитать стратегии: {error}"))
    })?;

    let mut paths = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| AppError::diagnostics().with_detail(error.to_string()))?;
        let path = entry.path();
        let Some(filename) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if is_general_bat_name(filename) {
            paths.push(path);
        }
    }
    paths.sort_by_key(|path| {
        path.file_name()
            .map(|value| value.to_string_lossy().to_lowercase())
    });

    let mut found = Vec::with_capacity(paths.len());
    for path in paths {
        let filename = path.file_name().and_then(|value| value.to_str()).unwrap();
        let id = filename[..filename.len() - 4].to_string();
        let mut summary = StrategySummary {
            id: id.clone(),
            display_name: id.clone(),
            source_file: filename.to_string(),
            release: release.clone(),
            supported: false,
            unsupported_reason: None,
        };
        let launch_plan = match build_plan(&root, &path, &id, &executable) {
            Ok(plan) => {
                summary.supported = true;
                Some(plan)
            }
            Err(reason) => {
                summary.unsupported_reason = Some(reason);
                None
            }
        };
        found.push(DiscoveredStrategy {
            summary,
            launch_plan,
        });
    }
    Ok(found)
}

fn canonical_root(engine_root: &Path) -> Result<PathBuf, AppError> {
    let metadata = fs::symlink_metadata(engine_root).map_err(|error| {
        AppError::diagnostics().with_detail(format!("Не удалось проверить папку движка: {error}"))
    })?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(AppError::diagnostics()
            .with_detail("Папка движка должна быть обычным каталогом.".into()));
    }
    fs::canonicalize(engine_root).map_err(|error| {
        AppError::diagnostics().with_detail(format!("Не удалось проверить папку движка: {error}"))
    })
}

fn release_label(root: &Path) -> String {
    let Ok(value) = fs::read_to_string(root.join(".service").join("version.txt")) else {
        return "unknown".to_string();
    };
    let value = value.trim();
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ')
    {
        "unknown".to_string()
    } else {
        value.to_string()
    }
}

fn is_general_bat_name(filename: &str) -> bool {
    filename.len() >= 11
        && filename.to_ascii_lowercase().starts_with("general")
        && filename.to_ascii_lowercase().ends_with(".bat")
}

fn valid_strategy_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'_' | b'-' | b'.' | b'(' | b')')
        })
}

fn validate_batch_file(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let filename = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "Имя стратегии недоступно.".to_string())?;
    let id = filename
        .get(..filename.len().saturating_sub(4))
        .ok_or_else(|| "Имя стратегии недоступно.".to_string())?;
    if !is_general_bat_name(filename) || !valid_strategy_id(id) || path.parent() != Some(root) {
        return Err("Имя стратегии содержит недопустимые символы.".into());
    }
    let metadata =
        fs::symlink_metadata(path).map_err(|_| "Не удалось открыть файл стратегии.".to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("Стратегия должна быть обычным BAT-файлом.".into());
    }
    if metadata.len() == 0 || metadata.len() > MAX_STRATEGY_BYTES {
        return Err("Размер файла стратегии недопустим.".into());
    }
    let canonical =
        fs::canonicalize(path).map_err(|_| "Не удалось проверить путь стратегии.".to_string())?;
    if canonical.parent() != Some(root) || !canonical.is_file() {
        return Err("Путь стратегии выходит за пределы движка.".into());
    }
    Ok(canonical)
}

pub(crate) fn is_engine_executable_name(name: &OsStr) -> bool {
    ENGINE_EXECUTABLES
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

pub(crate) fn engine_executable(root: &Path) -> Result<PathBuf, String> {
    let root = canonical_root(root).map_err(|error| error.detail.unwrap_or(error.message))?;
    let bin_path = root.join("bin");
    let bin_metadata = fs::symlink_metadata(&bin_path)
        .map_err(|_| "В движке отсутствует папка bin.".to_string())?;
    if !bin_metadata.is_dir() || bin_metadata.file_type().is_symlink() {
        return Err("Папка bin должна быть обычным каталогом.".into());
    }
    let bin =
        fs::canonicalize(&bin_path).map_err(|_| "Не удалось проверить папку bin.".to_string())?;
    if bin.parent() != Some(root.as_path()) {
        return Err("Папка bin выходит за пределы движка.".into());
    }
    let mut executable = None;
    for name in ENGINE_EXECUTABLES {
        let path = bin.join(name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Не удалось проверить {name}: {error}")),
        };
        if executable.is_some() {
            return Err("В папке bin одновременно найдены winws.exe и winws2.exe.".into());
        }
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(format!("{name} должен быть обычным файлом."));
        }
        let path = fs::canonicalize(path)
            .map_err(|error| format!("Не удалось проверить путь {name}: {error}"))?;
        if path.parent() != Some(bin.as_path()) {
            return Err(format!("Путь {name} выходит за пределы папки bin."));
        }
        executable = Some(path);
    }
    executable.ok_or_else(|| "В папке bin отсутствуют winws.exe и winws2.exe.".into())
}

fn build_plan(
    root: &Path,
    path: &Path,
    id: &str,
    executable: &Result<PathBuf, String>,
) -> Result<LaunchPlan, String> {
    let batch_path = validate_batch_file(root, path)?;
    Ok(LaunchPlan {
        warp: false,
        strategy_id: id.to_string(),
        batch_path,
        executable_path: executable.clone()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!("zapret-strategy-test-{nonce}"));
            fs::create_dir_all(root.join("bin")).unwrap();
            fs::create_dir_all(root.join(".service")).unwrap();
            fs::write(root.join("bin/winws.exe"), b"placeholder").unwrap();
            fs::write(root.join(".service/version.txt"), b"2.0.0").unwrap();
            Self(root)
        }
        fn add_strategy(&self, name: &str, content: &[u8]) {
            fs::write(self.0.join(name), content).unwrap();
        }
        fn discover(&self) -> Vec<DiscoveredStrategy> {
            discover_strategies(&self.0).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn discovers_new_release_and_official_bat_without_parsing() {
        let fixture = Fixture::new();
        fixture.add_strategy(
            "general (FAKE TLS AUTO ALT2).bat",
            b"@echo off\r\ncall service.bat load_user_lists\r\nstart ...",
        );
        let found = fixture.discover();
        assert_eq!(found.len(), 1);
        assert!(found[0].summary.supported);
        assert_eq!(found[0].summary.release, "2.0.0");
        let plan = found[0].launch_plan.as_ref().unwrap();
        assert_eq!(plan.strategy_id, "general (FAKE TLS AUTO ALT2)");
        assert_eq!(
            plan.batch_path.parent(),
            Some(fs::canonicalize(&fixture.0).unwrap().as_path())
        );
    }

    #[test]
    fn runtime_generated_files_are_not_required() {
        let fixture = Fixture::new();
        // BAT encoding is the official script's concern, not a UTF-8 parser's.
        fixture.add_strategy(
            "general.bat",
            b"\xff\xfe\r\ncall service.bat load_user_lists",
        );
        assert!(fixture.discover()[0].summary.supported);
    }

    #[test]
    fn rejects_path_like_ids_and_bad_candidates() {
        let fixture = Fixture::new();
        fixture.add_strategy("general good.bat", b"echo ok");
        fixture.add_strategy("general&bad.bat", b"echo bad");
        fixture.add_strategy("general empty.bat", b"");
        fixture.add_strategy("service.bat", b"echo unrelated");
        let found = fixture.discover();
        assert_eq!(found.len(), 3);
        assert_eq!(
            found.iter().filter(|entry| entry.summary.supported).count(),
            1
        );
        let valid = found
            .iter()
            .find(|entry| entry.summary.id == "general good")
            .unwrap();
        assert_eq!(
            valid.launch_plan.as_ref().unwrap().batch_path,
            fs::canonicalize(fixture.0.join("general good.bat")).unwrap()
        );
    }

    #[test]
    fn rejects_oversized_strategy_and_missing_winws() {
        let fixture = Fixture::new();
        fixture.add_strategy("general.bat", &vec![b'x'; MAX_STRATEGY_BYTES as usize + 1]);
        assert!(!fixture.discover()[0].summary.supported);
        fixture.add_strategy("general.bat", b"echo ok");
        fs::remove_file(fixture.0.join("bin/winws.exe")).unwrap();
        assert!(!fixture.discover()[0].summary.supported);
    }
}

pub const WARP_SUFFIX: &str = " (WARP TEST)";
pub(crate) fn require_warp_option(id: &str) -> Result<(), AppError> {
    if id.ends_with(WARP_SUFFIX) && !crate::installation::warp_strategies_enabled() {
        return Err(AppError::new(
            "warp_disabled",
            "Варианты WARP выключены в параметрах установки.",
            "Запустите установщик и включите опцию WARP.",
        ));
    }
    Ok(())
}

const WARP_PORTS: &str = "500,1701,4500,8095,2408";

fn warp_batch(source: &str, legacy: bool) -> Result<String, AppError> {
    let (capture_flag, anchor, profile) = if legacy {
        (
            "--wf-udp=",
            "--filter-udp=443 ",
            "--dpi-desync=fake --dpi-desync-repeats=12 --dpi-desync-any-protocol=1 --dpi-desync-fake-unknown-udp=\"%BIN%ACTIVE_GAME_UDP.bin\" --dpi-desync-cutoff=n2",
        )
    } else {
        (
            "--wf-udp-out=",
            "--lua-init=@\"%LUA%zapret-antidpi.lua\" ^",
            "--out-range=-n2 --payload=all --lua-desync=fake:blob=ACTIVE_GAME:repeats=12:payload=all",
        )
    };
    let unsupported = || {
        AppError::diagnostics()
            .with_detail("Формат официального BAT не поддерживает вариант WARP.".into())
    };
    let (head, args) = source.split_once(capture_flag).ok_or_else(unsupported)?;
    if args.contains(capture_flag) {
        return Err(unsupported());
    }
    let ports_end = args.find(char::is_whitespace).ok_or_else(unsupported)?;
    let (prelude, rest) = args[ports_end..]
        .split_once(anchor)
        .ok_or_else(unsupported)?;
    let line_end = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let rule = format!("--filter-udp={WARP_PORTS} {profile} --new ^");
    let insert = if legacy {
        format!("{rule}{line_end}{anchor}")
    } else {
        format!("{anchor}{line_end}{rule}")
    };
    Ok(format!(
        "{head}{capture_flag}{},{WARP_PORTS}{prelude}{insert}{rest}",
        &args[..ports_end]
    ))
}

#[cfg(test)]
mod warp_tests {
    use super::*;
    #[test]
    fn adds_ports_and_one_profile_before_existing_filters() {
        let source = "start winws --wf-udp=443,%GameFilterUDP% ^\r\n--filter-udp=443 --new ^\r\n--filter-udp=443";
        let modified = warp_batch(source, true).unwrap();
        assert!(modified.contains("%GameFilterUDP%,500,1701,4500,8095,2408 ^"));
        assert_eq!(modified.matches("--filter-udp=500,").count(), 1);
        assert!(modified.ends_with("--filter-udp=443 --new ^\r\n--filter-udp=443"));
        assert!(warp_batch("echo unsupported", true).is_err());
        assert!(warp_batch(&format!("{source} --wf-udp=5"), true).is_err());
    }

    #[test]
    fn inserts_zapret2_profile_after_lua_setup_and_before_original_profiles() {
        let source = "start winws2 --wf-udp-out=443,%GameFilterUDP% ^\n--lua-init=@\"%LUA%zapret-antidpi.lua\" ^\n--template=h ^\n--new ^\n--filter-udp=443";
        let modified = warp_batch(source, false).unwrap();
        assert!(modified.contains(&format!("--wf-udp-out=443,%GameFilterUDP%,{WARP_PORTS} ^")));
        assert!(modified.contains(&format!(
            "zapret-antidpi.lua\" ^\n--filter-udp={WARP_PORTS} "
        )));
        assert!(modified.ends_with("--new ^\n--template=h ^\n--new ^\n--filter-udp=443"));
        assert!(warp_batch(source, true).is_err());
    }
}
