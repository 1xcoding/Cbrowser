use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui;
use serde_json::Value;
use wry::raw_window_handle::HasWindowHandle;
use wry::{
    NewWindowFeatures, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse, Rect,
    Theme, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
};

pub type Events = Arc<Mutex<Vec<AppEvent>>>;
pub type EguiCtx = egui::Context;

#[derive(Debug)]
pub enum AppEvent {
    Title {
        tab: usize,
        title: String,
    },
    LoadStarted {
        tab: usize,
        url: String,
    },
    LoadFinished {
        tab: usize,
        url: String,
    },
    Ipc {
        tab: usize,
        msg: Value,
    },
    NewWindow {
        tab: usize,
        url: String,
    },
    DownloadStarted {
        url: String,
        path: String,
    },
    DownloadFinished {
        url: String,
        path: Option<String>,
        ok: bool,
    },
    FindResult {
        tab: usize,
        count: i64,
    },
    PageData {
        tab: usize,
        json: String,
    },
}

pub fn emit(events: &Events, ctx: &EguiCtx, event: AppEvent) {
    if let Ok(mut queue) = events.lock() {
        queue.push(event);
    }
    ctx.request_repaint();
}

pub struct TabOptions {
    pub id: usize,
    pub zoom: f64,
    pub incognito: bool,
    pub html: Option<String>,
    pub url: Option<String>,
    pub downloads_dir: PathBuf,
    pub dark: bool,
    pub init_js: String,
}

pub fn build_webview<W: HasWindowHandle>(
    parent: &W,
    web_context: &mut WebContext,
    events: &Events,
    ctx: &EguiCtx,
    opts: TabOptions,
) -> wry::Result<WebView> {
    let id = opts.id;
    let init_js = opts.init_js;
    let downloads_dir = opts.downloads_dir;
    let zoom = opts.zoom;

    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        .with_initialization_script(init_js)
        .with_ipc_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            move |req: wry::http::Request<String>| {
                let msg = serde_json::from_str::<Value>(req.body()).unwrap_or(Value::Null);
                emit(&events, &ctx, AppEvent::Ipc { tab: id, msg });
            }
        })
        .with_document_title_changed_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            move |title: String| {
                emit(&events, &ctx, AppEvent::Title { tab: id, title });
            }
        })
        .with_on_page_load_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            move |event: PageLoadEvent, url: String| {
                let ev = match event {
                    PageLoadEvent::Started => AppEvent::LoadStarted { tab: id, url },
                    PageLoadEvent::Finished => AppEvent::LoadFinished { tab: id, url },
                };
                emit(&events, &ctx, ev);
            }
        })
        .with_new_window_req_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            move |url: String, _features: NewWindowFeatures| {
                emit(&events, &ctx, AppEvent::NewWindow { tab: id, url });
                NewWindowResponse::Deny
            }
        })
        .with_download_started_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            let dir = downloads_dir.clone();
            move |url: String, path: &mut PathBuf| -> bool {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| crate::util::file_name_from_url(&url));
                let name = crate::util::sanitize_filename(&name);
                let target = crate::util::unique_path(&dir, &name);
                *path = target.clone();
                emit(
                    &events,
                    &ctx,
                    AppEvent::DownloadStarted {
                        url,
                        path: target.display().to_string(),
                    },
                );
                true
            }
        })
        .with_download_completed_handler({
            let events = events.clone();
            let ctx = ctx.clone();
            move |url: String, path: Option<PathBuf>, ok: bool| {
                emit(
                    &events,
                    &ctx,
                    AppEvent::DownloadFinished {
                        url,
                        path: path.map(|p| p.display().to_string()),
                        ok,
                    },
                );
            }
        })
        .with_permission_handler(|_kind: PermissionKind| PermissionResponse::Allow)
        .with_navigation_handler(|_url: String| true)
        .with_hotkeys_zoom(false)
        .with_devtools(true)
        .with_browser_accelerator_keys(false)
        .with_focused(false)
        .with_theme(if opts.dark { Theme::Dark } else { Theme::Light });

    if opts.incognito {
        builder = builder.with_incognito(true);
    }
    if let Some(html) = opts.html {
        builder = builder.with_html(html);
    } else if let Some(url) = opts.url {
        builder = builder.with_url(url);
    }

    let webview = builder.build_as_child(parent)?;
    let _ = webview.set_bounds(Rect::default());
    let _ = webview.set_visible(false);
    let _ = webview.zoom(zoom);
    Ok(webview)
}

pub fn eval_find(webview: &WebView, events: &Events, ctx: &EguiCtx, tab: usize, query: &str, mode: i32) {
    let quoted = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_string());
    let js = format!(
        "(function(){{try{{return (typeof window.__cbFind === 'function') ? window.__cbFind({quoted}, {mode}) : 0;}}catch(e){{return 0;}}}})()"
    );
    let events = events.clone();
    let ctx = ctx.clone();
    let _ = webview.evaluate_script_with_callback(&js, move |raw: String| {
        let count = serde_json::from_str::<i64>(&raw).unwrap_or(0);
        emit(&events, &ctx, AppEvent::FindResult { tab, count });
    });
}

pub fn eval_page_data(webview: &WebView, events: &Events, ctx: &EguiCtx, tab: usize) {
    let events = events.clone();
    let ctx = ctx.clone();
    let _ = webview.evaluate_script_with_callback(crate::pages::PAGE_DATA_JS, move |raw: String| {
        emit(&events, &ctx, AppEvent::PageData { tab, json: raw });
    });
}
