use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Local, TimeZone};

use crate::storage::SearchEngine;

pub const NEWTAB_URL: &str = "cbrowser://newtab";

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    if let Some(base) = env_dir("APPDATA") {
        base.join("cbrowser")
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("cbrowser-data")
    }
}

pub fn webview_data_dir() -> PathBuf {
    if let Some(base) = env_dir("LOCALAPPDATA").or_else(|| env_dir("APPDATA")) {
        base.join("cbrowser").join("webview2")
    } else {
        data_dir().join("webview2")
    }
}

pub fn default_downloads_dir() -> PathBuf {
    if let Some(home) = env_dir("USERPROFILE") {
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        return home;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn looks_like_host(s: &str) -> bool {
    if s.contains("://") || s.contains(char::is_whitespace) {
        return false;
    }
    let host = s.split(['/', '?', '#']).next().unwrap_or(s);
    if host.is_empty() {
        return false;
    }
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.starts_with("localhost:") {
        return true;
    }
    let valid_chars = host
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']' | '%'));
    if !valid_chars || host.starts_with('.') || host.ends_with('.') || host.starts_with('-') {
        return false;
    }
    if host.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ':') {
        return host.contains('.');
    }
    match host.rsplit('.').next() {
        Some(tld) if host.contains('.') => tld.chars().any(|c| c.is_alphabetic()) && tld.len() >= 2,
        _ => false,
    }
}

pub fn normalize_input(input: &str, engine: SearchEngine) -> String {
    let s = input.trim();
    if s.is_empty() {
        return NEWTAB_URL.to_string();
    }
    let lower = s.to_ascii_lowercase();
    for scheme in [
        "http://",
        "https://",
        "file://",
        "ftp://",
        "about:",
        "cbrowser://",
        "data:",
        "view-source:",
    ] {
        if lower.starts_with(scheme) {
            return s.to_string();
        }
    }
    let bytes = s.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return format!("file:///{}", s.replace('\\', "/"));
    }
    if looks_like_host(s) {
        return format!("https://{s}");
    }
    engine.query_url(s)
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn file_name_from_url(url: &str) -> String {
    let parsed = url::Url::parse(url).ok();
    let raw = parsed
        .as_ref()
        .and_then(|u| u.path_segments())
        .and_then(|segs| segs.last())
        .filter(|s| !s.is_empty())
        .map(|s| percent_decode(s))
        .unwrap_or_else(|| "download".to_string());
    sanitize_filename(&raw)
}

pub fn sanitize_filename(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    out = out.trim().trim_matches('.').trim().to_string();
    if out.is_empty() {
        out = "page".to_string();
    }
    if out.chars().count() > 90 {
        out = out.chars().take(90).collect();
    }
    out
}

pub fn unique_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}"));
    let mut i = 1u32;
    loop {
        let candidate_name = match &ext {
            Some(ext) => format!("{stem} ({i}){ext}"),
            None => format!("{stem} ({i})"),
        };
        let candidate = dir.join(&candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
        if i > 9999 {
            return dir.join(format!("{stem}-{}{}", now_ts(), ext.unwrap_or_default()));
        }
    }
}

pub fn host_of(url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url) {
        if parsed.scheme() == "cbrowser" {
            return "cbrowser".to_string();
        }
        if let Some(host) = parsed.host_str() {
            let host = host.strip_prefix("www.").unwrap_or(host);
            if !host.is_empty() {
                return host.to_string();
            }
        }
        if parsed.scheme() == "file" {
            return "файл".to_string();
        }
    }
    String::new()
}


pub fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

pub fn format_ts(ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else {
        return String::new();
    };
    let today = Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        format!("Сегодня, {}", dt.format("%H:%M"))
    } else if Some(date) == today.pred_opt() {
        format!("Вчера, {}", dt.format("%H:%M"))
    } else if date.year() == today.year() {
        dt.format("%d.%m, %H:%M").to_string()
    } else {
        dt.format("%d.%m.%Y, %H:%M").to_string()
    }
}

pub fn day_label(ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else {
        return String::new();
    };
    let today = Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        "Сегодня".to_string()
    } else if Some(date) == today.pred_opt() {
        "Вчера".to_string()
    } else if date.year() == today.year() {
        dt.format("%d %B").to_string()
    } else {
        dt.format("%d.%m.%Y").to_string()
    }
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
