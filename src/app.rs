use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, Align, Color32, Label, Layout, Margin, RichText, Sense, Ui};
use serde_json::Value;
use wry::raw_window_handle::{HasWindowHandle, WindowHandle};
use wry::WebContext;

use crate::pages;
use crate::storage::{
    Bookmark, DownloadRecord, HistoryEntry, SearchEngine, Session, Settings, Store, TabSession,
    ThemeMode,
};
use crate::tab::{self, AppEvent, Events, TabOptions};
use crate::util;

const APP_NAME: &str = "cbrowser";
const MAX_HISTORY: usize = 3000;
const MAX_DOWNLOADS: usize = 100;
const MAX_CLOSED_TABS: usize = 20;

fn address_id() -> egui::Id {
    egui::Id::unique("cb_address_input")
}

fn find_id() -> egui::Id {
    egui::Id::unique("cb_find_input")
}

fn consume_shortcut(ctx: &egui::Context, mods: egui::Modifiers, key: egui::Key) -> bool {
    ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(mods, key)))
}

fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(match mode {
        ThemeMode::System => egui::ThemePreference::System,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    });
}

fn resolve_dark(ctx: &egui::Context, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or(false),
    }
}

struct Tab {
    id: usize,
    webview: wry::WebView,
    title: String,
    url: String,
    loading: bool,
    is_newtab: bool,
    incognito: bool,
    zoom: f64,
    visible: bool,
    last_bounds: Option<(i32, i32, u32, u32)>,
    can_back: bool,
    can_forward: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Browser,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Menu,
}

impl View {
    fn title(self) -> &'static str {
        match self {
            View::Browser => "",
            View::History => "История",
            View::Bookmarks => "Закладки",
            View::Downloads => "Загрузки",
            View::Settings => "Настройки",
            View::Menu => "Меню",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PageDataIntent {
    Save,
    ViewSource,
}

#[derive(Default)]
struct FindState {
    open: bool,
    query: String,
    count: i64,
    focus_request: bool,
    select_all: bool,
}

enum Action {
    NewTab,
    NewIncognitoTab,
    CloseTabAt(usize),
    SwitchTab(usize),
    Navigate(String),
    NavigateNewTab(String),
    Back,
    Forward,
    Reload,
    Stop,
    Home,
    ToggleBookmark,
    OpenView(View),
    CloseView,
    Print,
    SavePage,
    ViewSource,
    DevTools,
    Find,
    Fullscreen,
    DeleteHistory(usize),
    ClearHistory,
    DeleteBookmark(usize),
    ClearBookmarks,
    OpenDownloadsFolder,
    OpenDownload(usize),
    ShowInFolder(usize),
    RemoveDownload(usize),
    ClearDownloads,
    ClearBrowsingData,
    PickDownloadsDir,
    ResetDownloadsDir,
    ResetSettings,
    Quit,
}

pub struct BrowserApp {
    ctx: egui::Context,
    events: Events,
    web_context: WebContext,
    store: Store,
    tabs: Vec<Tab>,
    active: usize,
    next_id: usize,
    closed_tabs: Vec<String>,
    settings: Settings,
    last_theme: ThemeMode,
    history: Vec<HistoryEntry>,
    bookmarks: Vec<Bookmark>,
    downloads: Vec<DownloadRecord>,
    view: View,
    address: String,
    address_has_focus: bool,
    address_focus_request: bool,
    address_select_all: bool,
    find: FindState,
    find_request: Option<(String, i32)>,
    history_query: String,
    bookmarks_query: String,
    toast: Option<(String, f64)>,
    downloads_dir: PathBuf,
    dark: bool,
    started: bool,
    startup_session: Option<Session>,
    page_data_intent: Option<PageDataIntent>,
    pending_focus_webview: bool,
    periodic_at: f64,
    window_title: String,
    history_dirty: bool,
    session_dirty: bool,
    session_saved_at: f64,
    fullscreen: bool,
    webview_version: String,
}

impl BrowserApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let store = Store::new();
        let settings = store.load_settings();
        let history = store.load_history();
        let bookmarks = store.load_bookmarks();
        let downloads = store.load_downloads();
        let downloads_dir = settings
            .downloads_dir
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(util::default_downloads_dir);
        let web_context = WebContext::new(Some(util::webview_data_dir()));
        let events: Events = Arc::new(Mutex::new(Vec::new()));
        let ctx = cc.egui_ctx.clone();
        apply_theme(&ctx, settings.theme);
        let dark = resolve_dark(&ctx, settings.theme);
        let startup_session = if settings.restore_session {
            store.load_session()
        } else {
            None
        };
        let webview_version = wry::webview_version().unwrap_or_else(|_| "неизвестно".to_string());

        Self {
            ctx,
            events,
            web_context,
            store,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            closed_tabs: Vec::new(),
            last_theme: settings.theme,
            settings,
            history,
            bookmarks,
            downloads,
            view: View::Browser,
            address: String::new(),
            address_has_focus: false,
            address_focus_request: false,
            address_select_all: false,
            find: FindState::default(),
            find_request: None,
            history_query: String::new(),
            bookmarks_query: String::new(),
            toast: None,
            downloads_dir,
            dark,
            started: false,
            startup_session,
            page_data_intent: None,
            pending_focus_webview: false,
            periodic_at: 0.0,
            window_title: String::new(),
            history_dirty: false,
            session_dirty: false,
            session_saved_at: 0.0,
            fullscreen: false,
            webview_version,
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        let now = self.ctx.input(|i| i.time);
        self.toast = Some((text.into(), now + 2.6));
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn tab_index_by_id(&self, id: usize) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn bootstrap(&mut self, handle: &impl HasWindowHandle) {
        let mut restored = false;
        if let Some(session) = self.startup_session.take() {
            let urls: Vec<String> = session
                .tabs
                .into_iter()
                .map(|t| t.url)
                .filter(|u| !u.is_empty())
                .collect();
            if !urls.is_empty() {
                let n = urls.len();
                let target = session.active.min(n - 1);
                for (i, url) in urls.iter().enumerate() {
                    if i == target {
                        self.open_tab(handle, Some(url.clone()), false, true);
                    } else {
                        self.open_tab(handle, Some(url.clone()), false, true);
                    }
                }
                self.active = target.min(self.tabs.len().saturating_sub(1));
                restored = true;
            }
        }
        if !restored || self.tabs.is_empty() {
            self.open_tab(handle, None, false, false);
        }
        self.address = self.active_tab().map(|t| t.url.clone()).unwrap_or_default();
        self.pending_focus_webview = true;
    }

    fn after_tab_opened(&mut self, index: usize, background: bool) {
        if !background {
            self.active = index;
            self.address = self.tabs[index].url.clone();
            self.address_has_focus = false;
            self.address_focus_request = false;
            self.pending_focus_webview = true;
            self.view = View::Browser;
            self.find.open = false;
            self.find.query.clear();
            self.find.count = 0;
        }
        self.session_dirty = true;
    }

    fn open_tab(
        &mut self,
        handle: &impl HasWindowHandle,
        url: Option<String>,
        incognito: bool,
        background: bool,
    ) -> Option<usize> {
        let url = url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        match url.as_deref() {
            None | Some(util::NEWTAB_URL) | Some("about:newtab") => {
                let html = pages::new_tab_html(self.dark, self.settings.search_engine);
                self.open_html_tab(
                    handle,
                    html,
                    util::NEWTAB_URL.to_string(),
                    "Новая вкладка".to_string(),
                    true,
                    incognito,
                    background,
                )
            }
            Some(u) if u.starts_with("cbrowser://") => {
                match u.trim_start_matches("cbrowser://") {
                    "history" => self.set_view(View::History),
                    "bookmarks" => self.set_view(View::Bookmarks),
                    "settings" => self.set_view(View::Settings),
                    "downloads" => self.set_view(View::Downloads),
                    _ => {
                        let html = pages::new_tab_html(self.dark, self.settings.search_engine);
                        return self.open_html_tab(
                            handle,
                            html,
                            util::NEWTAB_URL.to_string(),
                            "Новая вкладка".to_string(),
                            true,
                            incognito,
                            background,
                        );
                    }
                }
                None
            }
            Some(u) => {
                let title = util::host_of(u);
                self.open_url_tab(handle, u.to_string(), title, incognito, background)
            }
        }
    }

    fn open_url_tab(
        &mut self,
        handle: &impl HasWindowHandle,
        url: String,
        title: String,
        incognito: bool,
        background: bool,
    ) -> Option<usize> {
        let tab_id = self.next_id;
        self.next_id += 1;
        let opts = TabOptions {
            id: tab_id,
            zoom: self.settings.default_zoom,
            incognito,
            html: None,
            url: Some(url.clone()),
            downloads_dir: self.downloads_dir.clone(),
            dark: self.dark,
            init_js: pages::init_js(),
        };
        match tab::build_webview(handle, &mut self.web_context, &self.events, &self.ctx, opts) {
            Ok(webview) => {
                let index = self.tabs.len();
                let title = if title.trim().is_empty() {
                    util::host_of(&url)
                } else {
                    title
                };
                self.tabs.push(Tab {
                    id: tab_id,
                    webview,
                    title,
                    url,
                    loading: true,
                    is_newtab: false,
                    incognito,
                    zoom: self.settings.default_zoom,
                    visible: false,
                    last_bounds: None,
                    can_back: false,
                    can_forward: false,
                });
                self.after_tab_opened(index, background);
                Some(index)
            }
            Err(err) => {
                self.toast(format!("Не удалось создать вкладку: {err}"));
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_html_tab(
        &mut self,
        handle: &impl HasWindowHandle,
        html: String,
        display_url: String,
        title: String,
        is_newtab: bool,
        incognito: bool,
        background: bool,
    ) -> Option<usize> {
        let tab_id = self.next_id;
        self.next_id += 1;
        let opts = TabOptions {
            id: tab_id,
            zoom: self.settings.default_zoom,
            incognito,
            html: Some(html),
            url: None,
            downloads_dir: self.downloads_dir.clone(),
            dark: self.dark,
            init_js: pages::init_js(),
        };
        match tab::build_webview(handle, &mut self.web_context, &self.events, &self.ctx, opts) {
            Ok(webview) => {
                let index = self.tabs.len();
                self.tabs.push(Tab {
                    id: tab_id,
                    webview,
                    title,
                    url: display_url,
                    loading: !is_newtab,
                    is_newtab,
                    incognito,
                    zoom: self.settings.default_zoom,
                    visible: false,
                    last_bounds: None,
                    can_back: false,
                    can_forward: false,
                });
                self.after_tab_opened(index, background);
                Some(index)
            }
            Err(err) => {
                self.toast(format!("Не удалось создать вкладку: {err}"));
                None
            }
        }
    }

    fn switch_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.active != index {
            self.active = index;
            self.session_dirty = true;
            self.find.open = false;
            self.find.query.clear();
            self.find.count = 0;
        }
        self.view = View::Browser;
        let url = self.tabs[index].url.clone();
        self.address = url;
        self.address_has_focus = false;
        self.address_focus_request = false;
        self.pending_focus_webview = true;
        self.periodic_at = 0.0;
    }

    fn close_tab(&mut self, handle: &impl HasWindowHandle, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        if !tab.is_newtab
            && !tab.incognito
            && !tab.url.is_empty()
            && tab.url != util::NEWTAB_URL
        {
            self.closed_tabs.push(tab.url.clone());
            if self.closed_tabs.len() > MAX_CLOSED_TABS {
                self.closed_tabs.remove(0);
            }
        }
        drop(tab);
        self.find.open = false;
        self.find.query.clear();
        self.find.count = 0;
        if self.tabs.is_empty() {
            self.open_tab(handle, None, false, false);
            self.active = 0;
        } else {
            if index < self.active {
                self.active -= 1;
            }
            if self.active >= self.tabs.len() {
                self.active = self.tabs.len() - 1;
            }
            self.pending_focus_webview = true;
            if self.view != View::Browser {
                self.view = View::Browser;
            }
        }
        self.address = self
            .tabs
            .get(self.active)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        self.address_has_focus = false;
        self.session_dirty = true;
    }

    fn navigate_active(&mut self, input: &str) {
        let url = util::normalize_input(input, self.settings.search_engine);
        self.view = View::Browser;
        self.load_url_in_active(&url);
    }

    fn load_url_in_active(&mut self, url: &str) {
        if url == util::NEWTAB_URL || url == "about:newtab" {
            if let Some(tab) = self.tabs.get_mut(self.active) {
                let html = pages::new_tab_html(self.dark, self.settings.search_engine);
                let _ = tab.webview.load_html(&html);
                tab.url = util::NEWTAB_URL.to_string();
                tab.title = "Новая вкладка".to_string();
                tab.is_newtab = true;
                tab.loading = false;
            }
            self.address = util::NEWTAB_URL.to_string();
            self.address_has_focus = false;
            self.find.open = false;
            return;
        }
        if let Some(inner) = url.strip_prefix("cbrowser://") {
            match inner {
                "history" => self.set_view(View::History),
                "bookmarks" => self.set_view(View::Bookmarks),
                "settings" => self.set_view(View::Settings),
                "downloads" => self.set_view(View::Downloads),
                other => self.toast(format!("Неизвестная внутренняя страница: {other}")),
            }
            return;
        }
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let _ = tab.webview.load_url(url);
            tab.is_newtab = false;
            tab.url = url.to_string();
            tab.title = String::new();
            tab.loading = true;
            tab.can_back = true;
            tab.can_forward = false;
        }
        self.address = url.to_string();
        self.address_has_focus = false;
        self.find.open = false;
        self.find.query.clear();
        self.find.count = 0;
    }

    fn reload_active(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            if tab.is_newtab {
                let html = pages::new_tab_html(self.dark, self.settings.search_engine);
                let _ = tab.webview.load_html(&html);
            } else {
                let _ = tab.webview.reload();
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.loading = true;
                }
            }
        }
        self.pending_focus_webview = true;
    }

    fn go_home(&mut self) {
        let home = util::normalize_input(&self.settings.homepage, self.settings.search_engine);
        self.view = View::Browser;
        self.load_url_in_active(&home);
        self.pending_focus_webview = true;
    }

    fn zoom_active(&mut self, factor: f64) {
        let mut pct = 100;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.zoom = (tab.zoom * factor).clamp(0.25, 5.0);
            let _ = tab.webview.zoom(tab.zoom);
            pct = (tab.zoom * 100.0).round() as i32;
        }
        self.toast(format!("Масштаб: {pct}%"));
    }

    fn zoom_reset(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.zoom = 1.0;
            let _ = tab.webview.zoom(1.0);
        }
        self.toast("Масштаб: 100%");
    }

    fn set_view(&mut self, view: View) {
        self.view = view;
        self.address_has_focus = false;
        self.address_focus_request = false;
        self.ctx.memory_mut(|m| m.surrender_focus(address_id()));
        self.ctx.memory_mut(|m| m.surrender_focus(find_id()));
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.focus_parent();
        }
    }

    fn open_find(&mut self) {
        self.view = View::Browser;
        self.find.open = true;
        self.find.focus_request = true;
        self.find.select_all = true;
        let _ = self.ctx.input_mut(|_| ());
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.focus_parent();
        }
    }

    fn close_find(&mut self) {
        if self.find.open {
            self.find.open = false;
            self.find.query.clear();
            self.find.count = 0;
            if let Some(tab) = self.tabs.get(self.active) {
                let _ = tab
                    .webview
                    .evaluate_script("try{window.__cbFind && window.__cbFind('', 0);}catch(e){}");
            }
        }
        self.find_request = None;
        self.pending_focus_webview = true;
    }

    fn find_step(&mut self, dir: i32) {
        if !self.find.open || self.find.query.is_empty() {
            return;
        }
        self.find_request = Some((self.find.query.clone(), dir));
    }

    fn toggle_bookmark(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.is_newtab || tab.url == util::NEWTAB_URL || tab.url.is_empty() {
            self.toast("Стартовую страницу нельзя добавить в закладки");
            return;
        }
        let url = tab.url.clone();
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            self.store.save_bookmarks(&self.bookmarks);
            self.toast("Удалено из закладок");
        } else {
            let title = if tab.title.trim().is_empty() {
                url.clone()
            } else {
                tab.title.clone()
            };
            self.bookmarks.push(Bookmark {
                url,
                title,
                added: util::now_ts(),
            });
            self.store.save_bookmarks(&self.bookmarks);
            self.toast("Добавлено в закладки");
        }
    }

    fn record_history(&mut self, url: &str, title: &str) {
        if !self.settings.save_history {
            return;
        }
        if url.is_empty() || url.starts_with("cbrowser://") || url.starts_with("about:") {
            return;
        }
        let now = util::now_ts();
        if let Some(last) = self.history.last_mut() {
            if last.url == url && now - last.time < 60 {
                last.time = now;
                if !title.trim().is_empty() {
                    last.title = title.to_string();
                }
                self.history_dirty = true;
                return;
            }
        }
        self.history.push(HistoryEntry {
            url: url.to_string(),
            title: title.to_string(),
            time: now,
        });
        if self.history.len() > MAX_HISTORY {
            let excess = self.history.len() - MAX_HISTORY;
            self.history.drain(0..excess);
        }
        self.history_dirty = true;
    }

    fn update_history_title(&mut self, url: &str, title: &str) {
        if title.trim().is_empty() {
            return;
        }
        if let Some(last) = self.history.last_mut() {
            if last.url == url {
                last.title = title.to_string();
                self.history_dirty = true;
            }
        }
    }

    fn request_page_data(&mut self, intent: PageDataIntent) {
        self.page_data_intent = Some(intent);
        if let Some(tab) = self.tabs.get(self.active) {
            tab::eval_page_data(&tab.webview, &self.events, &self.ctx, tab.id);
        }
    }

    fn save_session(&self) {
        let mut tabs: Vec<TabSession> = Vec::new();
        let mut active = 0usize;
        for (i, t) in self.tabs.iter().enumerate() {
            if t.incognito || t.is_newtab || t.url.is_empty() || t.url == util::NEWTAB_URL {
                if i == self.active && tabs.is_empty() {
                    active = 0;
                }
                continue;
            }
            if i == self.active {
                active = tabs.len();
            }
            tabs.push(TabSession {
                url: t.url.clone(),
            });
        }
        if tabs.is_empty() {
            return;
        }
        if active >= tabs.len() {
            active = tabs.len() - 1;
        }
        self.store.save_session(&Session { tabs, active });
    }

    fn persist_now(&mut self) {
        if self.history_dirty {
            self.history_dirty = false;
            self.store.save_history(&self.history);
        }
        if self.session_dirty {
            self.session_dirty = false;
            self.save_session();
        }
    }

    fn handle_shortcut(&mut self, handle: Option<&WindowHandle<'_>>, name: &str) {
        match name {
            "new-tab" => {
                if let Some(h) = handle {
                    self.open_tab(h, None, false, false);
                }
            }
            "new-incognito-tab" => {
                if let Some(h) = handle {
                    self.open_tab(h, None, true, false);
                }
            }
            "close-tab" => {
                if let Some(h) = handle {
                    self.close_tab(h, self.active);
                }
            }
            "reopen-tab" => {
                if let Some(url) = self.closed_tabs.pop() {
                    if let Some(h) = handle {
                        self.open_tab(h, Some(url), false, false);
                    }
                }
            }
            "next-tab" => {
                let n = self.tabs.len();
                if n > 1 {
                    self.switch_tab((self.active + 1) % n);
                }
            }
            "prev-tab" => {
                let n = self.tabs.len();
                if n > 1 {
                    self.switch_tab((self.active + n - 1) % n);
                }
            }
            "focus-address" => {
                self.view = View::Browser;
                self.address = self
                    .tabs
                    .get(self.active)
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                self.address_has_focus = false;
                self.address_focus_request = true;
                self.address_select_all = true;
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.focus_parent();
                }
            }
            "reload" | "hard-reload" => self.reload_active(),
            "back" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.go_back();
                }
                self.pending_focus_webview = true;
            }
            "forward" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.go_forward();
                }
                self.pending_focus_webview = true;
            }
            "home" => self.go_home(),
            "bookmark" => self.toggle_bookmark(),
            "history" => self.set_view(View::History),
            "downloads" => self.set_view(View::Downloads),
            "settings" => self.set_view(View::Settings),
            "menu" => self.set_view(View::Menu),
            "find" => self.open_find(),
            "find-next" => self.find_step(1),
            "find-prev" => self.find_step(-1),
            "print" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.print();
                }
            }
            "save-page" => self.request_page_data(PageDataIntent::Save),
            "view-source" => self.request_page_data(PageDataIntent::ViewSource),
            "zoom-in" => self.zoom_active(1.1),
            "zoom-out" => self.zoom_active(1.0 / 1.1),
            "zoom-reset" => self.zoom_reset(),
            "devtools" => {
                if let Some(t) = self.tabs.get(self.active) {
                    t.webview.open_devtools();
                }
            }
            "fullscreen" => {
                self.fullscreen = !self.fullscreen;
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            "escape" => {
                if self.find.open {
                    self.close_find();
                }
            }
            _ => {}
        }
    }

    fn handle_egui_shortcuts(
        &mut self,
        ctx: &egui::Context,
        handle: Option<&WindowHandle<'_>>,
    ) {
        use egui::Key;
        use egui::Modifiers;
        let c = Modifiers::CTRL;
        let cs = Modifiers::CTRL.plus(Modifiers::SHIFT);
        let a = Modifiers::ALT;
        let none = Modifiers::NONE;
        let shift = Modifiers::SHIFT;

        let mut name: Option<&'static str> = None;
        if consume_shortcut(ctx, c, Key::T) {
            name = Some("new-tab");
        } else if consume_shortcut(ctx, cs, Key::T) {
            name = Some("reopen-tab");
        } else if consume_shortcut(ctx, cs, Key::N) {
            name = Some("new-incognito-tab");
        } else if consume_shortcut(ctx, c, Key::W) {
            name = Some("close-tab");
        } else if consume_shortcut(ctx, cs, Key::Tab) {
            name = Some("prev-tab");
        } else if consume_shortcut(ctx, c, Key::Tab) {
            name = Some("next-tab");
        } else if consume_shortcut(ctx, c, Key::L) {
            name = Some("focus-address");
        } else if consume_shortcut(ctx, cs, Key::R) {
            name = Some("hard-reload");
        } else if consume_shortcut(ctx, c, Key::R) {
            name = Some("reload");
        } else if consume_shortcut(ctx, c, Key::D) {
            name = Some("bookmark");
        } else if consume_shortcut(ctx, c, Key::H) {
            name = Some("history");
        } else if consume_shortcut(ctx, c, Key::J) {
            name = Some("downloads");
        } else if consume_shortcut(ctx, c, Key::F) {
            name = Some("find");
        } else if consume_shortcut(ctx, c, Key::P) {
            name = Some("print");
        } else if consume_shortcut(ctx, c, Key::U) {
            name = Some("view-source");
        } else if consume_shortcut(ctx, c, Key::S) {
            name = Some("save-page");
        } else if consume_shortcut(ctx, c, Key::Comma) {
            name = Some("settings");
        } else if consume_shortcut(ctx, c, Key::Equals)
            || consume_shortcut(ctx, c, Key::Plus)
            || consume_shortcut(ctx, cs, Key::Plus)
        {
            name = Some("zoom-in");
        } else if consume_shortcut(ctx, c, Key::Minus) {
            name = Some("zoom-out");
        } else if consume_shortcut(ctx, c, Key::Num0) {
            name = Some("zoom-reset");
        } else if consume_shortcut(ctx, a, Key::ArrowLeft) {
            name = Some("back");
        } else if consume_shortcut(ctx, a, Key::ArrowRight) {
            name = Some("forward");
        } else if consume_shortcut(ctx, a, Key::Home) {
            name = Some("home");
        } else if consume_shortcut(ctx, none, Key::F5) {
            name = Some("reload");
        } else if consume_shortcut(ctx, none, Key::F12) {
            name = Some("devtools");
        } else if consume_shortcut(ctx, cs, Key::I) {
            name = Some("devtools");
        } else if consume_shortcut(ctx, none, Key::F11) {
            name = Some("fullscreen");
        } else if consume_shortcut(ctx, none, Key::F6) {
            name = Some("focus-address");
        } else if consume_shortcut(ctx, shift, Key::F3) {
            name = Some("find-prev");
        } else if consume_shortcut(ctx, none, Key::F3) {
            name = Some("find-next");
        }
        if let Some(n) = name {
            self.handle_shortcut(handle, n);
        }
    }

    fn process_events(&mut self, handle: Option<&WindowHandle<'_>>) {
        let events: Vec<AppEvent> = match self.events.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        };
        for ev in events {
            self.handle_event(handle, ev);
        }
    }

    fn handle_event(&mut self, handle: Option<&WindowHandle<'_>>, event: AppEvent) {
        match event {
            AppEvent::Title { tab, title } => {
                if let Some(idx) = self.tab_index_by_id(tab) {
                    self.tabs[idx].title = title.clone();
                    let url = self.tabs[idx].url.clone();
                    if !self.tabs[idx].is_newtab {
                        self.update_history_title(&url, &title);
                    }
                }
            }
            AppEvent::LoadStarted { tab, url } => {
                let Some(idx) = self.tab_index_by_id(tab) else {
                    return;
                };
                let internal = url.is_empty()
                    || url == "about:blank"
                    || url.starts_with("about:")
                    || url.starts_with("data:");
                let incognito = self.tabs[idx].incognito;
                if !internal {
                    self.tabs[idx].is_newtab = false;
                    self.tabs[idx].url = url.clone();
                    self.tabs[idx].loading = true;
                    if idx == self.active && !self.address_has_focus {
                        self.address = url;
                    }
                    if incognito {
                        self.tabs[idx].loading = false;
                    }
                    self.session_dirty = true;
                } else {
                    self.tabs[idx].loading = true;
                }
            }
            AppEvent::LoadFinished { tab, url } => {
                let Some(idx) = self.tab_index_by_id(tab) else {
                    return;
                };
                let internal = url.is_empty()
                    || url == "about:blank"
                    || url.starts_with("about:")
                    || url.starts_with("data:");
                let incognito = self.tabs[idx].incognito;
                self.tabs[idx].loading = false;
                if !internal {
                    self.tabs[idx].is_newtab = false;
                    self.tabs[idx].url = url.clone();
                    if idx == self.active && !self.address_has_focus {
                        self.address = url.clone();
                    }
                    if !incognito {
                        let title = self.tabs[idx].title.clone();
                        self.record_history(&url, &title);
                    }
                    self.session_dirty = true;
                }
            }
            AppEvent::Ipc { tab, msg } => {
                let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match kind {
                    "shortcut" => {
                        if let Some(name) = msg.get("name").and_then(|v| v.as_str()) {
                            let name = name.to_string();
                            self.handle_shortcut(handle, &name);
                        }
                    }
                    "search" => {
                        if let Some(q) = msg.get("query").and_then(|v| v.as_str()) {
                            if self.tab_index_by_id(tab) == Some(self.active) {
                                let q = q.to_string();
                                self.navigate_active(&q);
                                self.pending_focus_webview = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            AppEvent::NewWindow { tab, url } => {
                if url.is_empty() || url == "about:blank" {
                    return;
                }
                let incognito = self
                    .tab_index_by_id(tab)
                    .map(|i| self.tabs[i].incognito)
                    .unwrap_or(false);
                if let Some(h) = handle {
                    self.open_tab(h, Some(url), incognito, false);
                }
            }
            AppEvent::DownloadStarted { url, path } => {
                self.downloads.push(DownloadRecord {
                    url,
                    path,
                    done: false,
                    ok: false,
                    time: util::now_ts(),
                });
                if self.downloads.len() > MAX_DOWNLOADS {
                    let excess = self.downloads.len() - MAX_DOWNLOADS;
                    self.downloads.drain(0..excess);
                }
                self.store.save_downloads(&self.downloads);
                self.toast("Загрузка файла начата");
            }
            AppEvent::DownloadFinished { url, path, ok } => {
                let mut target = None;
                for i in (0..self.downloads.len()).rev() {
                    if !self.downloads[i].done && self.downloads[i].url == url {
                        target = Some(i);
                        break;
                    }
                }
                let idx = match target {
                    Some(i) => i,
                    None => {
                        self.downloads.push(DownloadRecord {
                            url: url.clone(),
                            path: path.clone().unwrap_or_default(),
                            done: true,
                            ok,
                            time: util::now_ts(),
                        });
                        self.downloads.len() - 1
                    }
                };
                self.downloads[idx].done = true;
                self.downloads[idx].ok = ok;
                if let Some(p) = path {
                    self.downloads[idx].path = p;
                }
                let name = self.downloads[idx].file_name();
                self.store.save_downloads(&self.downloads);
                if ok {
                    self.toast(format!("Загружено: {name}"));
                } else {
                    self.toast(format!("Ошибка загрузки: {name}"));
                }
            }
            AppEvent::FindResult { tab, count } => {
                if self.tab_index_by_id(tab) == Some(self.active) {
                    self.find.count = count;
                }
            }
            AppEvent::PageData { tab, json } => {
                let Some(_idx) = self.tab_index_by_id(tab) else {
                    return;
                };
                let Some(intent) = self.page_data_intent.take() else {
                    return;
                };
                let value: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
                let html = value
                    .get("html")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let title = value
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let url = value
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if html.is_empty() {
                    self.toast("Не удалось получить данные страницы");
                    return;
                }
                match intent {
                    PageDataIntent::Save => {
                        let base = if title.trim().is_empty() {
                            "page".to_string()
                        } else {
                            util::sanitize_filename(&title)
                        };
                        let name = format!("{base}.html");
                        let path = util::unique_path(&self.downloads_dir, &name);
                        match std::fs::write(&path, html.as_bytes()) {
                            Ok(_) => self.toast(format!(
                                "Страница сохранена: {}",
                                path.display()
                            )),
                            Err(err) => {
                                self.toast(format!("Не удалось сохранить страницу: {err}"))
                            }
                        }
                    }
                    PageDataIntent::ViewSource => {
                        let source = pages::source_html(&title, &url, &html);
                        let display = format!("view-source:{url}");
                        let tab_title = if title.trim().is_empty() {
                            "Исходный код".to_string()
                        } else {
                            format!("Исходный код: {}", util::truncate(&title, 60))
                        };
                        if let Some(h) = handle {
                            self.open_html_tab(
                                h, source, display, tab_title, false, false, false,
                            );
                        }
                    }
                }
            }
        }
    }

    fn apply_action(&mut self, handle: Option<&WindowHandle<'_>>, action: Action) {
        match action {
            Action::NewTab => {
                if let Some(h) = handle {
                    self.open_tab(h, None, false, false);
                }
            }
            Action::NewIncognitoTab => {
                if let Some(h) = handle {
                    self.open_tab(h, None, true, false);
                }
            }
            Action::CloseTabAt(i) => {
                if let Some(h) = handle {
                    self.close_tab(h, i);
                }
            }
            Action::SwitchTab(i) => self.switch_tab(i),
            Action::Navigate(input) => {
                self.ctx.memory_mut(|m| m.surrender_focus(address_id()));
                self.address_has_focus = false;
                self.navigate_active(&input);
                self.pending_focus_webview = true;
            }
            Action::NavigateNewTab(url) => {
                if let Some(h) = handle {
                    self.open_tab(h, Some(url), false, false);
                }
            }
            Action::Back => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.go_back();
                }
                self.pending_focus_webview = true;
            }
            Action::Forward => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.go_forward();
                }
                self.pending_focus_webview = true;
            }
            Action::Reload => self.reload_active(),
            Action::Stop => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    let _ = t.webview.evaluate_script("window.stop()");
                    t.loading = false;
                }
            }
            Action::Home => self.go_home(),
            Action::ToggleBookmark => self.toggle_bookmark(),
            Action::OpenView(v) => self.set_view(v),
            Action::CloseView => {
                self.view = View::Browser;
                self.pending_focus_webview = true;
            }
            Action::Print => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.print();
                }
            }
            Action::SavePage => self.request_page_data(PageDataIntent::Save),
            Action::ViewSource => self.request_page_data(PageDataIntent::ViewSource),
            Action::DevTools => {
                if let Some(t) = self.tabs.get(self.active) {
                    t.webview.open_devtools();
                }
            }
            Action::Find => self.open_find(),
            Action::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Action::DeleteHistory(idx) => {
                if idx < self.history.len() {
                    self.history.remove(idx);
                    self.history_dirty = true;
                }
            }
            Action::ClearHistory => {
                self.history.clear();
                self.history_dirty = true;
                self.store.save_history(&self.history);
                self.history_dirty = false;
                self.toast("История очищена");
            }
            Action::DeleteBookmark(idx) => {
                if idx < self.bookmarks.len() {
                    self.bookmarks.remove(idx);
                    self.store.save_bookmarks(&self.bookmarks);
                }
            }
            Action::ClearBookmarks => {
                self.bookmarks.clear();
                self.store.save_bookmarks(&self.bookmarks);
                self.toast("Закладки очищены");
            }
            Action::OpenDownloadsFolder => {
                let dir = self.downloads_dir.clone();
                open_in_explorer(&dir);
            }
            Action::OpenDownload(idx) => {
                if let Some(d) = self.downloads.get(idx) {
                    let path = PathBuf::from(&d.path);
                    if path.exists() {
                        open_path(&path);
                    } else {
                        self.toast("Файл не найден");
                    }
                }
            }
            Action::ShowInFolder(idx) => {
                if let Some(d) = self.downloads.get(idx) {
                    let path = PathBuf::from(&d.path);
                    if path.exists() {
                        reveal_in_explorer(&path);
                    } else {
                        let dir = self.downloads_dir.clone();
                        open_in_explorer(&dir);
                    }
                }
            }
            Action::RemoveDownload(idx) => {
                if idx < self.downloads.len() {
                    self.downloads.remove(idx);
                    self.store.save_downloads(&self.downloads);
                }
            }
            Action::ClearDownloads => {
                self.downloads.clear();
                self.store.save_downloads(&self.downloads);
            }
            Action::ClearBrowsingData => {
                for t in &self.tabs {
                    let _ = t.webview.clear_all_browsing_data();
                }
                self.toast("Данные браузера (кэш и cookies) очищены");
            }
            Action::PickDownloadsDir => {
                let picked = rfd::FileDialog::new()
                    .set_directory(&self.downloads_dir)
                    .pick_folder();
                if let Some(dir) = picked {
                    self.downloads_dir = dir.clone();
                    self.settings.downloads_dir = Some(dir.display().to_string());
                    self.store.save_settings(&self.settings);
                    self.toast("Папка загрузок изменена");
                }
            }
            Action::ResetDownloadsDir => {
                self.settings.downloads_dir = None;
                self.downloads_dir = util::default_downloads_dir();
                self.store.save_settings(&self.settings);
                self.toast("Папка загрузок сброшена");
            }
            Action::ResetSettings => {
                self.settings = Settings::default();
                self.downloads_dir = util::default_downloads_dir();
                self.store.save_settings(&self.settings);
                self.toast("Настройки сброшены");
            }
            Action::Quit => {
                self.persist_now();
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn periodic_sync(&mut self, now: f64) {
        if now - self.periodic_at < 0.25 {
            return;
        }
        self.periodic_at = now;
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        if let Ok(url) = tab.webview.url() {
            if !url.is_empty() && url != "about:blank" && !url.starts_with("data:") {
                if tab.is_newtab {
                    if !url.starts_with("about:") {
                        tab.is_newtab = false;
                        tab.url = url.clone();
                        if !self.address_has_focus {
                            self.address = url;
                        }
                        self.session_dirty = true;
                    }
                } else if url != tab.url && !url.starts_with("about:") {
                    tab.url = url.clone();
                    if !self.address_has_focus {
                        self.address = url;
                    }
                    self.session_dirty = true;
                }
            }
        }
        if let Ok(b) = tab.webview.can_go_back() {
            tab.can_back = b;
        }
        if let Ok(f) = tab.webview.can_go_forward() {
            tab.can_forward = f;
        }
    }

    fn persist_periodic(&mut self, now: f64) {
        if self.history_dirty {
            self.history_dirty = false;
            self.store.save_history(&self.history);
        }
        if self.session_dirty && now - self.session_saved_at > 1.5 {
            self.session_dirty = false;
            self.session_saved_at = now;
            self.save_session();
        }
    }

    fn apply_webview_layout(&mut self, ctx: &egui::Context, area: egui::Rect) {
        let show = self.view == View::Browser && !self.tabs.is_empty();
        let ppp = ctx.pixels_per_point();
        let x = (area.min.x * ppp).round() as i32;
        let y = (area.min.y * ppp).round() as i32;
        let w = ((area.width() * ppp).round() as i64).max(0) as u32;
        let h = ((area.height() * ppp).round() as i64).max(0) as u32;
        let active = self.active;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let want_visible = show && i == active && w > 8 && h > 8;
            if tab.visible != want_visible {
                let _ = tab.webview.set_visible(want_visible);
                tab.visible = want_visible;
            }
            if i == active && want_visible {
                let bounds = (x, y, w, h);
                if tab.last_bounds != Some(bounds) {
                    let _ = tab.webview.set_bounds(wry::Rect {
                        position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(
                            x, y,
                        )),
                        size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(w, h)),
                    });
                    tab.last_bounds = Some(bounds);
                }
            }
        }
        if self.pending_focus_webview && show && !self.address_has_focus {
            if let Some(tab) = self.tabs.get(active) {
                let _ = tab.webview.focus();
            }
            self.pending_focus_webview = false;
        }
    }

    fn apply_window_title(&mut self, ctx: &egui::Context) {
        let title = match self.view {
            View::Browser => match self.tabs.get(self.active) {
                Some(tab) => {
                    let name = if !tab.title.trim().is_empty() {
                        tab.title.clone()
                    } else if tab.is_newtab {
                        "Новая вкладка".to_string()
                    } else if tab.loading {
                        "Загрузка…".to_string()
                    } else if !tab.url.is_empty() {
                        util::host_of(&tab.url)
                    } else {
                        "Новая вкладка".to_string()
                    };
                    if tab.incognito {
                        format!("{name} — приватная вкладка — {APP_NAME}")
                    } else {
                        format!("{name} — {APP_NAME}")
                    }
                }
                None => APP_NAME.to_string(),
            },
            v => format!("{} — {APP_NAME}", v.title()),
        };
        if self.window_title != title {
            self.window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some((text, until)) = self.toast.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now >= until {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("cb_toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -26.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(32, 36, 44))
                    .corner_radius(10.0)
                    .inner_margin(Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(text)
                                .color(Color32::from_rgb(238, 242, 248))
                                .size(14.0),
                        );
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn tabs_bar_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            egui::ScrollArea::horizontal()
                .id_salt("tabs_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for i in 0..self.tabs.len() {
                            let selected = i == self.active;
                            let tab = &self.tabs[i];
                            let raw_title = if !tab.title.trim().is_empty() {
                                tab.title.clone()
                            } else if tab.is_newtab {
                                "Новая вкладка".to_string()
                            } else if tab.loading {
                                "Загрузка…".to_string()
                            } else if let Some(h) = Some(util::host_of(&tab.url)) {
                                if h.is_empty() {
                                    tab.url.clone()
                                } else {
                                    h
                                }
                            } else {
                                tab.url.clone()
                            };
                            let label = util::truncate(&raw_title, 24);
                            let full_title = if tab.url.is_empty() {
                                raw_title.clone()
                            } else {
                                format!("{raw_title}\n{}", tab.url)
                            };
                            let btn = egui::Button::new(RichText::new(label).size(13.0))
                                .selected(selected)
                                .corner_radius(8.0)
                                .min_size(egui::vec2(0.0, 26.0));
                            let resp = ui.add(btn).on_hover_text(full_title);
                            if resp.clicked() {
                                action = Some(Action::SwitchTab(i));
                            } else if resp.middle_clicked() {
                                action = Some(Action::CloseTabAt(i));
                            }
                            let close = ui.add(
                                egui::Button::new(RichText::new("×").size(14.0))
                                    .frame(false)
                                    .min_size(egui::vec2(20.0, 26.0)),
                            );
                            if close.on_hover_text("Закрыть вкладку (Ctrl+W)").clicked() {
                                action = Some(Action::CloseTabAt(i));
                            }
                        }
                        ui.add_space(4.0);
                        let add = ui.add(
                            egui::Button::new(RichText::new("+").size(18.0))
                                .frame(false)
                                .min_size(egui::vec2(26.0, 26.0)),
                        );
                        if add.on_hover_text("Новая вкладка (Ctrl+T)").clicked() {
                            action = Some(Action::NewTab);
                        }
                    });
                });
        });
        action
    }

    fn toolbar_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        let bar = ui.max_rect();
        let (can_back, can_forward, loading, is_newtab, tab_url) = match self.tabs.get(self.active) {
            Some(t) => (
                t.can_back,
                t.can_forward,
                t.loading,
                t.is_newtab,
                t.url.clone(),
            ),
            None => (false, false, false, true, String::new()),
        };

        // Левая группа кнопок навигации.
        let left_w: f32 = 172.0;
        let left_rect =
            egui::Rect::from_min_size(bar.min, egui::vec2(left_w.min(bar.width() * 0.4), bar.height()));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if tool_button(ui, "←", "Назад (Alt+←)", can_back).clicked() {
                    action = Some(Action::Back);
                }
                if tool_button(ui, "→", "Вперёд (Alt+→)", can_forward).clicked() {
                    action = Some(Action::Forward);
                }
                if loading {
                    if tool_button(ui, "×", "Остановить загрузку", true).clicked() {
                        action = Some(Action::Stop);
                    }
                } else if tool_button(ui, "↻", "Обновить (Ctrl+R)", true).clicked() {
                    action = Some(Action::Reload);
                }
                if tool_button(ui, "⌂", "Домашняя страница", true).clicked() {
                    action = Some(Action::Home);
                }
            },
        );

        // Правая группа: меню и закладка.
        let right_w: f32 = 80.0;
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(bar.right() - right_w.min(bar.width() * 0.3), bar.top()),
            bar.max,
        );
        let bookmarked = !is_newtab
            && !tab_url.is_empty()
            && self.bookmarks.iter().any(|b| b.url == tab_url);
        let star_tip = if bookmarked {
            "Удалить из закладок (Ctrl+D)"
        } else {
            "Добавить в закладки (Ctrl+D)"
        };
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if burger_button(ui, "Меню").clicked() {
                    action = Some(Action::OpenView(View::Menu));
                }
                if star_button(ui, bookmarked, star_tip).clicked() {
                    action = Some(Action::ToggleBookmark);
                }
            },
        );

        // Адресная строка между группами.
        let field_rect = egui::Rect::from_min_max(
            egui::pos2(left_rect.right() + 6.0, bar.top()),
            egui::pos2(right_rect.left() - 6.0, bar.bottom()),
        );
        if field_rect.width() > 80.0 {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(field_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    let id = address_id();
                    if self.address_focus_request {
                        self.address_focus_request = false;
                        ui.memory_mut(|m| m.request_focus(id));
                        self.address_select_all = true;
                    }
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.address)
                            .id(id)
                            .desired_width(field_rect.width())
                            .hint_text("Введите адрес или поисковый запрос")
                            .margin(Margin::symmetric(10, 6)),
                    );
                    self.address_has_focus = resp.has_focus();
                    if self.address_select_all && resp.has_focus() {
                        self.address_select_all = false;
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                            state.cursor.set_char_range(Some(
                                egui::text::CCursorRange::select_all_str(&self.address),
                            ));
                            state.store(ui.ctx(), id);
                        }
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let text = self.address.clone();
                        action = Some(Action::Navigate(text));
                    } else if resp.has_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        self.address = tab_url.clone();
                        ui.memory_mut(|m| m.surrender_focus(id));
                        self.address_has_focus = false;
                        self.pending_focus_webview = true;
                    }
                },
            );
        }
        action
    }
    fn find_bar_ui(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        let mut request: Option<i32> = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label("Найти на странице:");
            let id = find_id();
            if self.find.focus_request {
                self.find.focus_request = false;
                ui.memory_mut(|m| m.request_focus(id));
                self.find.select_all = true;
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.find.query)
                    .id(id)
                    .desired_width(280.0)
                    .hint_text("Текст для поиска")
                    .margin(Margin::symmetric(8, 5)),
            );
            if self.find.select_all && resp.has_focus() {
                self.find.select_all = false;
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                    state.cursor.set_char_range(Some(
                        egui::text::CCursorRange::select_all_str(&self.find.query),
                    ));
                    state.store(ui.ctx(), id);
                }
            }
            if resp.changed() {
                self.find.count = 0;
                request = Some(0);
            }
            if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                request = Some(1);
            }
            if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
            if ui
                .add(egui::Button::new("←").min_size(egui::vec2(28.0, 24.0)))
                .on_hover_text("Предыдущее (Shift+F3)")
                .clicked()
            {
                request = Some(-1);
            }
            if ui
                .add(egui::Button::new("→").min_size(egui::vec2(28.0, 24.0)))
                .on_hover_text("Следующее (F3)")
                .clicked()
            {
                request = Some(1);
            }
            if !self.find.query.trim().is_empty() {
                if self.find.count > 0 {
                    ui.label(
                        RichText::new(format!("Совпадений: {}", self.find.count)).size(13.0),
                    );
                } else {
                    ui.label(
                        RichText::new("Не найдено")
                            .size(13.0)
                            .color(Color32::from_rgb(220, 90, 90)),
                    );
                }
            }
            if ui
                .add(egui::Button::new("×").min_size(egui::vec2(28.0, 24.0)))
                .on_hover_text("Закрыть поиск (Esc)")
                .clicked()
            {
                close = true;
            }
        });
        if let Some(mode) = request {
            self.find_request = Some((self.find.query.clone(), mode));
        }
        close
    }

    fn history_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.horizontal(|ui| {
            ui.heading(RichText::new("История").size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Закрыть").clicked() {
                    action = Some(Action::CloseView);
                }
                if ui
                    .add_enabled(
                        !self.history.is_empty(),
                        egui::Button::new("Очистить историю"),
                    )
                    .clicked()
                {
                    action = Some(Action::ClearHistory);
                }
            });
        });
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.history_query)
                .id(egui::Id::unique("cb_history_search"))
                .desired_width(420.0)
                .hint_text("Поиск по истории")
                .margin(Margin::symmetric(8, 5)),
        );
        ui.add_space(8.0);
        let muted = ui.visuals().weak_text_color();
        let accent = ui.visuals().hyperlink_color;
        if self.history.is_empty() {
            ui.label(
                RichText::new("История пуста. Посещённые страницы будут появляться здесь.")
                    .color(muted),
            );
            return action;
        }
        let q = self.history_query.trim().to_lowercase();
        let total = self.history.len();
        let mut last_day = String::new();
        let mut nav: Option<String> = None;
        let mut nav_new: Option<String> = None;
        let mut del: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("cb_history_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0usize;
                for idx in (0..total).rev() {
                    let e = &self.history[idx];
                    if !q.is_empty()
                        && !e.url.to_lowercase().contains(&q)
                        && !e.title.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    shown += 1;
                    let day = util::day_label(e.time);
                    if day != last_day {
                        if !last_day.is_empty() {
                            ui.add_space(10.0);
                        }
                        last_day = day.clone();
                        ui.label(RichText::new(day).strong().size(14.0).color(accent));
                    }
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if e.title.trim().is_empty() {
                                e.url.clone()
                            } else {
                                e.title.clone()
                            };
                            let r1 = ui
                                .add(
                                    Label::new(
                                        RichText::new(util::truncate(&title, 110)).size(14.5),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text(format!(
                                    "{} — {}",
                                    util::format_ts(e.time),
                                    e.url
                                ))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r1.clicked() {
                                nav = Some(e.url.clone());
                            }
                            let r2 = ui
                                .add(
                                    Label::new(
                                        RichText::new(util::truncate(&e.url, 130))
                                            .size(12.0)
                                            .color(muted),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r2.clicked() {
                                nav = Some(e.url.clone());
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .small_button("×")
                                .on_hover_text("Удалить из истории")
                                .clicked()
                            {
                                del = Some(idx);
                            }
                            if ui
                                .small_button("+")
                                .on_hover_text("Открыть в новой вкладке")
                                .clicked()
                            {
                                nav_new = Some(e.url.clone());
                            }
                        });
                    });
                    ui.separator();
                }
                if shown == 0 {
                    ui.label(RichText::new("Ничего не найдено").color(muted));
                }
            });
        if let Some(u) = nav {
            action = Some(Action::Navigate(u));
        } else if let Some(u) = nav_new {
            action = Some(Action::NavigateNewTab(u));
        } else if let Some(i) = del {
            action = Some(Action::DeleteHistory(i));
        }
        action
    }

    fn bookmarks_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Закладки").size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Закрыть").clicked() {
                    action = Some(Action::CloseView);
                }
                if ui
                    .add_enabled(
                        !self.bookmarks.is_empty(),
                        egui::Button::new("Очистить закладки"),
                    )
                    .clicked()
                {
                    action = Some(Action::ClearBookmarks);
                }
            });
        });
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.bookmarks_query)
                .id(egui::Id::unique("cb_bookmarks_search"))
                .desired_width(420.0)
                .hint_text("Поиск по закладкам")
                .margin(Margin::symmetric(8, 5)),
        );
        ui.add_space(8.0);
        let muted = ui.visuals().weak_text_color();
        if self.bookmarks.is_empty() {
            ui.label(
                RichText::new(
                    "Закладок пока нет. Добавляйте страницы звёздочкой в адресной строке или по Ctrl+D.",
                )
                .color(muted),
            );
            return action;
        }
        let q = self.bookmarks_query.trim().to_lowercase();
        let total = self.bookmarks.len();
        let mut nav: Option<String> = None;
        let mut nav_new: Option<String> = None;
        let mut del: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("cb_bookmarks_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0usize;
                for idx in 0..total {
                    let e = &self.bookmarks[idx];
                    if !q.is_empty()
                        && !e.url.to_lowercase().contains(&q)
                        && !e.title.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    shown += 1;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if e.title.trim().is_empty() {
                                e.url.clone()
                            } else {
                                e.title.clone()
                            };
                            let r1 = ui
                                .add(
                                    Label::new(
                                        RichText::new(util::truncate(&title, 110)).size(14.5),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text(format!(
                                    "{}\nДобавлено: {}",
                                    e.url,
                                    util::format_ts(e.added)
                                ))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r1.clicked() {
                                nav = Some(e.url.clone());
                            }
                            let r2 = ui
                                .add(
                                    Label::new(
                                        RichText::new(util::truncate(&e.url, 130))
                                            .size(12.0)
                                            .color(muted),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r2.clicked() {
                                nav = Some(e.url.clone());
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .small_button("×")
                                .on_hover_text("Удалить закладку")
                                .clicked()
                            {
                                del = Some(idx);
                            }
                            if ui
                                .small_button("+")
                                .on_hover_text("Открыть в новой вкладке")
                                .clicked()
                            {
                                nav_new = Some(e.url.clone());
                            }
                        });
                    });
                    ui.separator();
                }
                if shown == 0 {
                    ui.label(RichText::new("Ничего не найдено").color(muted));
                }
            });
        if let Some(u) = nav {
            action = Some(Action::Navigate(u));
        } else if let Some(u) = nav_new {
            action = Some(Action::NavigateNewTab(u));
        } else if let Some(i) = del {
            action = Some(Action::DeleteBookmark(i));
        }
        action
    }

    fn downloads_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Загрузки").size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Закрыть").clicked() {
                    action = Some(Action::CloseView);
                }
                if ui
                    .add_enabled(
                        !self.downloads.is_empty(),
                        egui::Button::new("Очистить список"),
                    )
                    .clicked()
                {
                    action = Some(Action::ClearDownloads);
                }
                if ui.button("Открыть папку").clicked() {
                    action = Some(Action::OpenDownloadsFolder);
                }
            });
        });
        ui.add_space(6.0);
        let muted = ui.visuals().weak_text_color();
        ui.label(
            RichText::new(format!("Папка загрузок: {}", self.downloads_dir.display()))
                .size(12.5)
                .color(muted),
        );
        ui.add_space(8.0);
        if self.downloads.is_empty() {
            ui.label(RichText::new("Загрузок пока не было.").color(muted));
            return action;
        }
        let total = self.downloads.len();
        let mut open: Option<usize> = None;
        let mut show: Option<usize> = None;
        let mut remove: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("cb_downloads_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for idx in (0..total).rev() {
                    let d = &self.downloads[idx];
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let name = d.file_name();
                            let r1 = ui
                                .add(
                                    Label::new(RichText::new(util::truncate(&name, 90)).size(14.5))
                                        .sense(Sense::click()),
                                )
                                .on_hover_text(&d.path)
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r1.clicked() {
                                open = Some(idx);
                            }
                            let status = if !d.done {
                                "Загружается…".to_string()
                            } else if d.ok {
                                format!("Готово · {}", util::format_ts(d.time))
                            } else {
                                format!("Ошибка загрузки · {}", util::format_ts(d.time))
                            };
                            let status_color = if d.done && d.ok {
                                muted
                            } else if d.done {
                                Color32::from_rgb(220, 90, 90)
                            } else {
                                ui.visuals().hyperlink_color
                            };
                            ui.label(RichText::new(status).size(12.0).color(status_color));
                            ui.label(
                                RichText::new(util::truncate(&d.url, 120))
                                    .size(11.5)
                                    .color(muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .small_button("×")
                                .on_hover_text("Убрать из списка")
                                .clicked()
                            {
                                remove = Some(idx);
                            }
                            if ui
                                .small_button("Папка")
                                .on_hover_text("Показать в папке")
                                .clicked()
                            {
                                show = Some(idx);
                            }
                            if d.done && d.ok {
                                if ui
                                    .small_button("Открыть")
                                    .on_hover_text("Открыть файл")
                                    .clicked()
                                {
                                    open = Some(idx);
                                }
                            }
                        });
                    });
                    ui.separator();
                }
            });
        if let Some(i) = remove {
            action = Some(Action::RemoveDownload(i));
        } else if let Some(i) = show {
            action = Some(Action::ShowInFolder(i));
        } else if let Some(i) = open {
            action = Some(Action::OpenDownload(i));
        }
        action
    }

    fn settings_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Настройки").size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Закрыть").clicked() {
                    action = Some(Action::CloseView);
                }
            });
        });
        ui.add_space(10.0);
        let mut changed = false;
        let muted = ui.visuals().weak_text_color();

        egui::ScrollArea::vertical()
            .id_salt("cb_settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(560.0);
                ui.label(RichText::new("Общие").strong().size(15.0));
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label("Поисковая система:");
                    egui::ComboBox::from_id_salt("cb_search_engine")
                        .selected_text(self.settings.search_engine.label())
                        .show_ui(ui, |ui| {
                            for e in SearchEngine::ALL {
                                if ui
                                    .selectable_value(
                                        &mut self.settings.search_engine,
                                        e,
                                        e.label(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Домашняя страница:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.homepage)
                                .desired_width(350.0)
                                .hint_text(util::NEWTAB_URL)
                                .margin(Margin::symmetric(8, 5)),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.label(
                    RichText::new("Введите адрес сайта или cbrowser://newtab для стартовой страницы.")
                        .size(12.0)
                        .color(muted),
                );
                ui.add_space(6.0);

                if ui
                    .checkbox(&mut self.settings.restore_session, "Восстанавливать вкладки при запуске")
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut self.settings.save_history, "Сохранять историю посещений")
                    .changed()
                {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Тема оформления:");
                    egui::ComboBox::from_id_salt("cb_theme")
                        .selected_text(self.settings.theme.label())
                        .show_ui(ui, |ui| {
                            for t in ThemeMode::ALL {
                                if ui
                                    .selectable_value(&mut self.settings.theme, t, t.label())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Масштаб новых вкладок:");
                    let mut pct = (self.settings.default_zoom * 100.0).round() as i32;
                    if ui
                        .add(egui::Slider::new(&mut pct, 50..=200).suffix(" %"))
                        .changed()
                    {
                        self.settings.default_zoom = pct as f64 / 100.0;
                        changed = true;
                    }
                });
                ui.add_space(6.0);

                ui.label(RichText::new("Загрузки").strong().size(15.0));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Папка:");
                    ui.label(
                        RichText::new(self.downloads_dir.display().to_string())
                            .size(13.0)
                            .color(muted),
                    );
                });
                ui.horizontal(|ui| {
                    if ui.button("Выбрать папку…").clicked() {
                        action = Some(Action::PickDownloadsDir);
                    }
                    if self.settings.downloads_dir.is_some()
                        && ui.button("По умолчанию").clicked()
                    {
                        action = Some(Action::ResetDownloadsDir);
                    }
                });
                ui.add_space(10.0);

                ui.label(RichText::new("Приватность и данные").strong().size(15.0));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Очистить историю").clicked() {
                        action = Some(Action::ClearHistory);
                    }
                    if ui.button("Очистить кэш и cookies").clicked() {
                        action = Some(Action::ClearBrowsingData);
                    }
                    if ui.button("Сбросить настройки").clicked() {
                        action = Some(Action::ResetSettings);
                    }
                });
                ui.add_space(12.0);

                ui.label(RichText::new("О браузере").strong().size(15.0));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "cbrowser {} · движок WebView2 {}",
                        env!("CARGO_PKG_VERSION"),
                        self.webview_version
                    ))
                    .size(13.0),
                );
                ui.label(
                    RichText::new(format!(
                        "Профиль и данные: {}",
                        self.store.dir.display()
                    ))
                    .size(12.0)
                    .color(muted),
                );
                ui.add_space(6.0);
            });

        if changed {
            self.settings = self.settings.clone().clean();
            self.store.save_settings(&self.settings);
        }
        action
    }

    fn menu_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action: Option<Action> = None;
        ui.vertical_centered(|ui| {
            ui.add_space(18.0);
            ui.heading(RichText::new("Меню").size(22.0));
            ui.add_space(14.0);
            let items: Vec<(&str, &str, Action)> = vec![
                ("Новая вкладка", "Ctrl+T", Action::NewTab),
                (
                    "Новая приватная вкладка",
                    "Ctrl+Shift+N",
                    Action::NewIncognitoTab,
                ),
                ("История", "Ctrl+H", Action::OpenView(View::History)),
                ("Закладки", "Ctrl+D — добавить", Action::OpenView(View::Bookmarks)),
                ("Загрузки", "Ctrl+J", Action::OpenView(View::Downloads)),
                ("Найти на странице", "Ctrl+F", Action::Find),
                ("Сохранить страницу", "Ctrl+S", Action::SavePage),
                ("Печать", "Ctrl+P", Action::Print),
                ("Исходный код", "Ctrl+U", Action::ViewSource),
                ("Инструменты разработчика", "F12", Action::DevTools),
                ("Настройки", "Ctrl+,", Action::OpenView(View::Settings)),
                ("На весь экран", "F11", Action::Fullscreen),
                ("Выход", "", Action::Quit),
            ];
            for (label, shortcut, act) in items {
                let text = if shortcut.is_empty() {
                    label.to_string()
                } else {
                    format!("{label}    ·    {shortcut}")
                };
                if ui
                    .add_sized(
                        [360.0, 34.0],
                        egui::Button::new(RichText::new(text).size(14.5)),
                    )
                    .clicked()
                {
                    action = Some(act);
                }
                ui.add_space(3.0);
            }
            ui.add_space(8.0);
            if ui
                .add_sized(
                    [360.0, 32.0],
                    egui::Button::new(RichText::new("Закрыть меню").size(14.0)),
                )
                .clicked()
            {
                action = Some(Action::CloseView);
            }
        });
        action
    }
}

impl eframe::App for BrowserApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let handle_res = frame.window_handle();
        let handle: Option<&WindowHandle<'_>> = handle_res.as_ref().ok();

        self.dark = resolve_dark(&ctx, self.settings.theme);

        if !self.started {
            self.started = true;
            if let Some(h) = handle {
                self.bootstrap(h);
            }
        }

        // Применяем тему, если она изменилась в настройках.
        if self.last_theme != self.settings.theme {
            apply_theme(&ctx, self.settings.theme);
            self.last_theme = self.settings.theme;
        }

        if let Some(h) = handle {
            self.handle_egui_shortcuts(&ctx, Some(h));
        }
        self.process_events(handle);

        let panel_fill = ui.visuals().panel_fill;
        let content_bg = ui.visuals().extreme_bg_color;

        let mut action: Option<Action> = None;

        let tabs_bar = egui::Panel::top("cb_tabs_bar")
            .exact_size(38.0)
            .frame(
                egui::Frame::NONE
                    .fill(panel_fill)
                    .inner_margin(Margin::symmetric(8, 5)),
            )
            .show(ui, |ui| self.tabs_bar_ui(ui));
        if let Some(a) = tabs_bar.inner {
            action = Some(a);
        }

        let toolbar = egui::Panel::top("cb_toolbar")
            .exact_size(48.0)
            .frame(
                egui::Frame::NONE
                    .fill(panel_fill)
                    .inner_margin(Margin::symmetric(8, 7)),
            )
            .show(ui, |ui| self.toolbar_ui(ui));
        if let Some(a) = toolbar.inner {
            action = Some(a);
        }

        if self.view == View::Browser && self.find.open {
            let close = egui::Panel::top("cb_find_bar")
                .exact_size(40.0)
                .frame(
                    egui::Frame::NONE
                        .fill(panel_fill)
                        .inner_margin(Margin::symmetric(10, 6)),
                )
                .show(ui, |ui| self.find_bar_ui(ui))
                .inner;
            if close {
                self.close_find();
            }
        }

        let is_browser = self.view == View::Browser;
        let frame_style = if is_browser {
            egui::Frame::NONE.fill(content_bg)
        } else {
            egui::Frame::NONE
                .fill(content_bg)
                .inner_margin(Margin::same(22))
        };
        let central = egui::CentralPanel::default()
            .frame(frame_style)
            .show(ui, |ui| match self.view {
                View::Browser => None,
                View::History => self.history_ui(ui),
                View::Bookmarks => self.bookmarks_ui(ui),
                View::Downloads => self.downloads_ui(ui),
                View::Settings => self.settings_ui(ui),
                View::Menu => self.menu_ui(ui),
            });
        let content_rect = central.response.rect;
        if let Some(a) = central.inner {
            action = Some(a);
        }

        if let Some(a) = action {
            if let Some(h) = handle {
                self.apply_action(Some(h), a);
            } else {
                self.apply_action(None, a);
            }
        }

        // Отложенный поиск по странице.
        if let Some((query, mode)) = self.find_request.take() {
            if let Some(tab) = self.tabs.get(self.active) {
                tab::eval_find(&tab.webview, &self.events, &self.ctx, tab.id, &query, mode);
            }
        }

        self.apply_webview_layout(&ctx, content_rect);

        let now = ctx.input(|i| i.time);
        self.periodic_sync(now);
        self.persist_periodic(now);
        self.apply_window_title(&ctx);
        self.draw_toast(&ctx);

        if ctx.input(|i| i.viewport().close_requested()) {
            self.persist_now();
        }

        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

fn star_button(ui: &mut Ui, filled: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), Sense::click());
    let visuals = ui.style().interact(&resp);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, egui::CornerRadius::same(6), visuals.weak_bg_fill);
    }
    let c = rect.center();
    let r_out = 8.5_f32;
    let r_in = 3.8_f32;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { r_out } else { r_in };
        pts.push(c + egui::vec2(ang.cos() * r, ang.sin() * r));
    }
    if filled {
        let color = Color32::from_rgb(250, 204, 21);
        for i in 0..10 {
            let p1 = pts[i];
            let p2 = pts[(i + 1) % 10];
            painter.add(egui::Shape::convex_polygon(
                vec![c, p1, p2],
                color,
                egui::Stroke::NONE,
            ));
        }
    } else {
        let mut line = pts.clone();
        line.push(pts[0]);
        painter.add(egui::Shape::line(
            line,
            egui::Stroke::new(1.5, visuals.fg_stroke.color),
        ));
    }
    resp.on_hover_text(tip)
}

fn burger_button(ui: &mut Ui, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), Sense::click());
    let visuals = ui.style().interact(&resp);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, egui::CornerRadius::same(6), visuals.weak_bg_fill);
    }
    let c = rect.center();
    let stroke = egui::Stroke::new(1.8, visuals.fg_stroke.color);
    for dy in [-5.5_f32, 0.0, 5.5] {
        painter.line_segment([c + egui::vec2(-8.0, dy), c + egui::vec2(8.0, dy)], stroke);
    }
    resp.on_hover_text(tip)
}
fn tool_button(ui: &mut Ui, label: &str, tip: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(17.0))
        .frame(false)
        .min_size(egui::vec2(30.0, 28.0));
    let resp = ui.add_enabled(enabled, btn);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

fn open_in_explorer(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

fn reveal_in_explorer(path: &std::path::Path) {
    let arg = format!("/select,\"{}\"", path.display());
    let _ = std::process::Command::new("explorer").arg(arg).spawn();
}

fn open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", &path.to_string_lossy()])
        .spawn();
}
