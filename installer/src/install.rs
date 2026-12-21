use std::cmp::Ordering;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub const APP_NAME: &str = "cbrowser";
pub const VERSION: &str = env!("CBROWSER_VERSION");
pub const PAYLOAD: &[u8] = include_bytes!("../../target/release/cbrowser.exe");

const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\cbrowser";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type Reporter<'a> = &'a mut dyn FnMut(u8, &str);

#[derive(Clone)]
pub struct InstallOptions {
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            desktop_shortcut: true,
            start_menu_shortcut: true,
        }
    }
}

#[derive(Clone)]
pub struct UninstallOptions {
    pub remove_user_data: bool,
}

impl Default for UninstallOptions {
    fn default() -> Self {
        Self {
            remove_user_data: false,
        }
    }
}

pub fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn roaming_appdata() -> PathBuf {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn install_dir() -> PathBuf {
    local_appdata().join("Programs").join(APP_NAME)
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("cbrowser.exe")
}

pub fn uninstaller_exe() -> PathBuf {
    install_dir().join("uninstall.exe")
}

pub fn desktop_dir() -> PathBuf {
    shell_folder("Desktop").unwrap_or_else(|| {
        std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Desktop"))
            .unwrap_or_else(|| PathBuf::from("Desktop"))
    })
}

pub fn start_menu_programs_dir() -> PathBuf {
    shell_folder("Programs").unwrap_or_else(|| {
        PathBuf::from(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs")
    })
}

fn shell_folder(name: &str) -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders")
        .ok()?;
    let raw: String = key.get_value(name).ok()?;
    let expanded = expand_env(&raw);
    if expanded.is_empty() {
        None
    } else {
        Some(PathBuf::from(expanded))
    }
}

fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let var = &after[..end];
                match std::env::var(var) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => {
                        out.push('%');
                        out.push_str(var);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn registry_version() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(UNINSTALL_KEY).ok()?;
    key.get_value::<String, _>("DisplayVersion").ok()
}

pub fn installed_version() -> Option<String> {
    if let Some(v) = registry_version() {
        return Some(v);
    }
    if installed_exe().is_file() {
        return Some("неизвестна".to_string());
    }
    None
}

pub fn is_installed() -> bool {
    installed_exe().is_file() || registry_version().is_some()
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn parts(v: &str) -> Vec<u64> {
        v.split(['.', '-', '+'])
            .map(|p| p.trim_start_matches('v').parse::<u64>().unwrap_or(0))
            .collect()
    }
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

fn kill_running(image: &str) {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/F", "/IM", image])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.status();
    std::thread::sleep(Duration::from_millis(500));
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)
        .map_err(|e| format!("Не удалось записать {}: {e}", tmp.display()))?;
    let mut last_err: Option<io::Error> = None;
    for _ in 0..10 {
        match fs::rename(&tmp, path) {
            Ok(_) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!(
        "Не удалось заменить {}: {}",
        path.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "неизвестная ошибка".to_string())
    ))
}

fn copy_atomic(from: &Path, to: &Path) -> Result<(), String> {
    let tmp = to.with_extension("tmp");
    fs::copy(from, &tmp).map_err(|e| format!("Не удалось скопировать {}: {e}", from.display()))?;
    let mut last_err: Option<io::Error> = None;
    for _ in 0..10 {
        match fs::rename(&tmp, to) {
            Ok(_) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!(
        "Не удалось заменить {}: {}",
        to.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "неизвестная ошибка".to_string())
    ))
}

pub fn install(opts: &InstallOptions, report: Reporter) -> Result<(), String> {
    report(5, "Подготовка…");
    let dir = install_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", dir.display()))?;

    report(15, "Закрытие запущенного cbrowser…");
    kill_running("cbrowser.exe");

    report(30, "Распаковка cbrowser.exe…");
    write_atomic(&installed_exe(), PAYLOAD)?;

    report(55, "Установка средства удаления…");
    install_uninstaller(&dir)?;

    report(70, "Создание ярлыков…");
    create_shortcuts(opts)?;

    report(88, "Регистрация в системе…");
    write_registry(&dir)?;

    report(100, "Готово");
    Ok(())
}

fn install_uninstaller(dir: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| format!("Не удалось определить путь установщика: {e}"))?;
    let target = dir.join("uninstall.exe");
    if paths_equal(&me, &target) {
        return Ok(());
    }
    copy_atomic(&me, &target)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x.to_string_lossy().eq_ignore_ascii_case(&y.to_string_lossy()),
        _ => a == b,
    }
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn make_lnk(
    lnk_path: &Path,
    target: &Path,
    workdir: &Path,
    args: Option<&str>,
    icon_target: Option<&Path>,
    description: &str,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", parent.display()))?;
    }

    // Ярлыки создаём через WScript.Shell: он формирует .lnk в формате,
    // который Проводник Windows корректно понимает вместе с иконкой.
    let mut script = String::new();
    script.push_str("$ErrorActionPreference = 'Stop'; ");
    script.push_str("$ws = New-Object -ComObject WScript.Shell; ");
    script.push_str(&format!(
        "$s = $ws.CreateShortcut({}); ",
        ps_quote(&lnk_path.display().to_string())
    ));
    script.push_str(&format!(
        "$s.TargetPath = {}; ",
        ps_quote(&target.display().to_string())
    ));
    script.push_str(&format!(
        "$s.WorkingDirectory = {}; ",
        ps_quote(&workdir.display().to_string())
    ));
    script.push_str(&format!("$s.Description = {}; ", ps_quote(description)));
    if let Some(a) = args {
        script.push_str(&format!("$s.Arguments = {}; ", ps_quote(a)));
    }
    if let Some(icon) = icon_target {
        script.push_str(&format!(
            "$s.IconLocation = {}; ",
            ps_quote(&format!("{},0", icon.display()))
        ));
    }
    script.push_str("$s.Save();");

    let utf16: Vec<u8> = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let encoded = base64_encode(&utf16);

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        &encoded,
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|e| format!("Не удалось запустить PowerShell для создания ярлыка: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Не удалось создать ярлык {}: {}",
            lnk_path.display(),
            err.trim()
        ));
    }
    Ok(())
}

fn create_shortcuts(opts: &InstallOptions) -> Result<(), String> {
    let exe = installed_exe();
    let dir = install_dir();
    if opts.desktop_shortcut {
        let lnk = desktop_dir().join("cbrowser.lnk");
        make_lnk(&lnk, &exe, &dir, None, Some(&exe), "cbrowser — браузер")?;
    }
    if opts.start_menu_shortcut {
        let folder = start_menu_programs_dir().join(APP_NAME);
        make_lnk(
            &folder.join("cbrowser.lnk"),
            &exe,
            &dir,
            None,
            Some(&exe),
            "cbrowser — браузер",
        )?;
        let un = uninstaller_exe();
        if un.is_file() {
            make_lnk(
                &folder.join("Удалить cbrowser.lnk"),
                &un,
                &dir,
                Some("--uninstall"),
                Some(&exe),
                "Удалить cbrowser",
            )?;
        }
    }
    Ok(())
}

fn remove_shortcuts() {
    let _ = fs::remove_file(desktop_dir().join("cbrowser.lnk"));
    let _ = fs::remove_dir_all(start_menu_programs_dir().join(APP_NAME));
    let _ = fs::remove_file(start_menu_programs_dir().join("cbrowser.lnk"));
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total += dir_size_bytes(&path);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn write_registry(dir: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_KEY)
        .map_err(|e| format!("Не удалось записать реестр: {e}"))?;
    let exe = installed_exe();
    let un = uninstaller_exe();
    let put = |name: &str, value: String| {
        key.set_value(name, &value)
            .map_err(|e| format!("Реестр ({name}): {e}"))
    };
    put("DisplayName", APP_NAME.to_string())?;
    put("DisplayVersion", VERSION.to_string())?;
    put("Publisher", APP_NAME.to_string())?;
    put("InstallLocation", dir.display().to_string())?;
    put("DisplayIcon", exe.display().to_string())?;
    put("UninstallString", format!("\"{}\" --uninstall", un.display()))?;
    put(
        "QuietUninstallString",
        format!("\"{}\" --uninstall --silent", un.display()),
    )?;
    key.set_value("NoModify", &1u32)
        .map_err(|e| format!("Реестр (NoModify): {e}"))?;
    key.set_value("NoRepair", &1u32)
        .map_err(|e| format!("Реестр (NoRepair): {e}"))?;
    let size_kb = (dir_size_bytes(dir) / 1024) as u32;
    key.set_value("EstimatedSize", &size_kb)
        .map_err(|e| format!("Реестр (EstimatedSize): {e}"))?;
    Ok(())
}

fn remove_path_retry(path: &Path) {
    for _ in 0..12 {
        let res = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        if res.is_ok() || !path.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(180));
    }
}

pub fn uninstall(opts: &UninstallOptions, report: Reporter) -> Result<(), String> {
    report(5, "Подготовка…");
    kill_running("cbrowser.exe");

    report(20, "Удаление ярлыков…");
    remove_shortcuts();

    report(40, "Удаление записей реестра…");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_KEY);

    if opts.remove_user_data {
        report(55, "Удаление истории, закладок и данных профиля…");
        let _ = fs::remove_dir_all(roaming_appdata().join(APP_NAME));
        let _ = fs::remove_dir_all(local_appdata().join(APP_NAME));
    }

    report(70, "Удаление файлов…");
    let dir = install_dir();
    let me = std::env::current_exe().ok();
    let me_inside_dir = me
        .as_ref()
        .map(|m| m.starts_with(&dir))
        .unwrap_or(false);
    if dir.exists() {
        let entries: Vec<PathBuf> = fs::read_dir(&dir)
            .map_err(|e| format!("Не удалось прочитать {}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        for path in entries {
            if let Some(m) = &me {
                if paths_equal(m, &path) {
                    continue;
                }
            }
            remove_path_retry(&path);
        }
        if !me_inside_dir {
            for _ in 0..10 {
                if fs::remove_dir(&dir).is_ok() || !dir.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
    }

    report(100, "Готово");
    Ok(())
}

pub fn launch_installed() -> Result<(), String> {
    let exe = installed_exe();
    if !exe.is_file() {
        return Err("cbrowser.exe не найден".to_string());
    }
    Command::new(&exe)
        .current_dir(install_dir())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Не удалось запустить cbrowser: {e}"))
}

pub fn relaunch_uninstall_from_temp(silent: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| format!("Не удалось определить путь: {e}"))?;
    let temp = std::env::temp_dir().join(format!("cbrowser-uninstall-{}.exe", std::process::id()));
    fs::copy(&me, &temp).map_err(|e| format!("Не удалось подготовить удаление: {e}"))?;
    let mut cmd = Command::new(&temp);
    cmd.arg("--uninstall").arg("--from-temp");
    if silent {
        cmd.arg("--silent");
    }
    cmd.spawn()
        .map_err(|e| format!("Не удалось запустить удаление: {e}"))?;
    Ok(())
}

pub fn schedule_self_delete() {
    if let Ok(me) = std::env::current_exe() {
        if me.starts_with(std::env::temp_dir()) {
            let script = format!(
                "ping 127.0.0.1 -n 3 > nul & del /F /Q \"{}\"",
                me.display()
            );
            let mut cmd = Command::new("cmd");
            cmd.args(["/C", &script])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.spawn();
        }
    }
}
