use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Ui};

use crate::install::{self, InstallOptions, UninstallOptions};

const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);
const ACCENT_DARK: Color32 = Color32::from_rgb(37, 99, 235);
const DANGER: Color32 = Color32::from_rgb(204, 62, 62);
const SUCCESS: Color32 = Color32::from_rgb(34, 160, 90);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Install,
    Uninstall,
}

enum Phase {
    Ready,
    Working,
    Done,
    Failed(String),
}

enum Msg {
    Step(u8, String),
    Done(Result<(), String>),
}

pub struct SetupApp {
    mode: Mode,
    phase: Phase,
    progress: f32,
    status: String,
    opts: InstallOptions,
    uninstall_opts: UninstallOptions,
    rx: Option<Receiver<Msg>>,
    installed_version: Option<String>,
    was_installed: bool,
    install_path: String,
    close_at: Option<f64>,
    cleanup_scheduled: bool,
    launch_error: Option<String>,
}

impl SetupApp {
    pub fn new(cc: &eframe::CreationContext<'_>, mode: Mode) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.set_theme(egui::ThemePreference::System);
        let installed_version = install::installed_version();
        let was_installed = install::is_installed();
        Self {
            mode,
            phase: Phase::Ready,
            progress: 0.0,
            status: String::new(),
            opts: InstallOptions::default(),
            uninstall_opts: UninstallOptions::default(),
            rx: None,
            installed_version,
            was_installed,
            install_path: install::install_dir().display().to_string(),
            close_at: None,
            cleanup_scheduled: false,
            launch_error: None,
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Working;
        self.progress = 0.0;
        self.status = "Подготовка…".to_string();
        self.launch_error = None;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = self.opts.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |p: u8, s: &str| {
                let _ = tx.send(Msg::Step(p, s.to_string()));
                ctx.request_repaint();
            };
            let result = install::install(&opts, &mut report);
            let _ = tx.send(Msg::Done(result));
            ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Working;
        self.progress = 0.0;
        self.status = "Подготовка…".to_string();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = self.uninstall_opts.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |p: u8, s: &str| {
                let _ = tx.send(Msg::Step(p, s.to_string()));
                ctx.request_repaint();
            };
            let result = install::uninstall(&opts, &mut report);
            let _ = tx.send(Msg::Done(result));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut done: Option<Result<(), String>> = None;
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    Msg::Step(p, s) => {
                        self.progress = (p as f32 / 100.0).clamp(0.0, 1.0);
                        self.status = s;
                    }
                    Msg::Done(res) => done = Some(res),
                }
            }
        }
        if let Some(res) = done {
            self.rx = None;
            match res {
                Ok(()) => {
                    self.progress = 1.0;
                    self.phase = Phase::Done;
                    self.status = match self.mode {
                        Mode::Install => {
                            if self.was_installed {
                                "Обновление завершено".to_string()
                            } else {
                                "Установка завершена".to_string()
                            }
                        }
                        Mode::Uninstall => "cbrowser удалён".to_string(),
                    };
                    if self.mode == Mode::Uninstall && !self.cleanup_scheduled {
                        self.cleanup_scheduled = true;
                        install::schedule_self_delete();
                        let now = ctx.input(|i| i.time);
                        self.close_at = Some(now + 1.3);
                    }
                }
                Err(err) => {
                    self.phase = Phase::Failed(err);
                }
            }
        }
    }

    fn install_verb(&self) -> String {
        match (&self.installed_version, self.was_installed) {
            (Some(installed), true) => {
                match installed.as_str() {
                    "неизвестна" => "Обновить".to_string(),
                    v => match install::compare_versions(v, install::VERSION) {
                        std::cmp::Ordering::Equal => "Переустановить".to_string(),
                        std::cmp::Ordering::Less => format!("Обновить до {}", install::VERSION),
                        std::cmp::Ordering::Greater => {
                            format!("Установить версию {}", install::VERSION)
                        }
                    },
                }
            }
            _ => "Установить".to_string(),
        }
    }

    fn header(&self, ui: &mut Ui) {
        let accent = if ui.visuals().dark_mode { ACCENT } else { ACCENT_DARK };
        ui.horizontal(|ui| {
            ui.label(RichText::new("c").size(34.0).strong().color(accent));
            ui.label(RichText::new("browser").size(34.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("версия {}", install::VERSION))
                        .size(13.0)
                        .color(ui.visuals().weak_text_color()),
                );
            });
        });
        ui.add_space(8.0);
        let title = match self.mode {
            Mode::Install => {
                if self.was_installed {
                    match &self.installed_version {
                        Some(v)
                            if v != "неизвестна"
                                && install::compare_versions(v, install::VERSION)
                                    == std::cmp::Ordering::Equal =>
                        {
                            "Переустановка cbrowser"
                        }
                        _ => "Обновление cbrowser",
                    }
                } else {
                    "Установка cbrowser"
                }
            }
            Mode::Uninstall => "Удаление cbrowser",
        };
        ui.label(RichText::new(title).size(22.0).strong());
        ui.add_space(4.0);
        let subtitle = match self.mode {
            Mode::Install => {
                "Браузер на Rust с движком WebView2. Установщик распакует приложение в папку пользователя, создаст ярлыки и зарегистрирует cbrowser в системе."
            }
            Mode::Uninstall => {
                "Будут удалены приложение cbrowser, ярлыки в меню «Пуск» и на рабочем столе, а также запись в списке установленных программ."
            }
        };
        ui.label(
            RichText::new(subtitle)
                .size(13.5)
                .color(ui.visuals().weak_text_color()),
        );
    }

    fn info_card(&self, ui: &mut Ui) {
        egui::Frame::NONE
            .fill(ui.visuals().extreme_bg_color)
            .corner_radius(10)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Папка установки").size(13.0).color(ui.visuals().weak_text_color()));
                    uiwith_gap(ui);
                    ui.label(RichText::new(&self.install_path).size(13.0));
                });
                if self.mode == Mode::Install {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Версия установщика").size(13.0).color(ui.visuals().weak_text_color()));
                        uiwith_gap(ui);
                        ui.label(RichText::new(install::VERSION).size(13.0));
                    });
                    if self.was_installed {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Установленная версия")
                                    .size(13.0)
                                    .color(ui.visuals().weak_text_color()),
                            );
                            uiwith_gap(ui);
                            ui.label(
                                RichText::new(
                                    self.installed_version
                                        .clone()
                                        .unwrap_or_else(|| "неизвестна".to_string()),
                                )
                                .size(13.0),
                            );
                        });
                    }
                }
            });
    }
}

fn uiwith_gap(ui: &mut Ui) {
    ui.add_space(12.0);
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);

        if let Some(t) = self.close_at {
            let now = ctx.input(|i| i.time);
            if now >= t {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let bg = ui.visuals().panel_fill;
        let accent = if ui.visuals().dark_mode { ACCENT } else { ACCENT_DARK };

        let bottom = egui::Panel::bottom("cb_setup_buttons")
            .exact_size(70.0)
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(Margin::symmetric(28, 16)),
            )
            .show(ui, |ui| self.buttons_ui(ui, &ctx));
        let _ = bottom;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg).inner_margin(Margin::symmetric(28, 24)))
            .show(ui, |ui| {
                self.header(ui);
                ui.add_space(16.0);
                self.info_card(ui);
                ui.add_space(18.0);

                match &self.phase {
                    Phase::Ready => {
                        if self.mode == Mode::Install {
                            if self.was_installed {
                                let text = match &self.installed_version {
                                    Some(v)
                                        if v != "неизвестна"
                                            && install::compare_versions(v, install::VERSION)
                                                == std::cmp::Ordering::Greater =>
                                    {
                                        format!(
                                            "На компьютере установлена более новая версия {v}. Запуск этого установщика заменит её на версию {}.",
                                            install::VERSION
                                        )
                                    }
                                    Some(v) if v != "неизвестна" => format!(
                                        "Установленная версия cbrowser будет обновлена с {v} до {}.",
                                        install::VERSION
                                    ),
                                    _ => "cbrowser уже установлен — файлы будут заменены.".to_string(),
                                };
                                ui.label(RichText::new(text).size(13.5));
                                ui.add_space(8.0);
                            }
                            if ui.checkbox(&mut self.opts.desktop_shortcut, "Создать ярлык на рабочем столе").changed() {}
                            ui.add_space(2.0);
                            if ui.checkbox(&mut self.opts.start_menu_shortcut, "Добавить в меню «Пуск»").changed() {}
                        } else {
                            if ui
                                .checkbox(
                                    &mut self.uninstall_opts.remove_user_data,
                                    "Удалить также историю, закладки и данные профиля",
                                )
                                .changed()
                            {}
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Без этой галочки настройки, история и закладки сохранятся.")
                                    .size(12.5)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                    }
                    Phase::Working => {
                        ui.label(RichText::new(&self.status).size(14.0));
                        ui.add_space(8.0);
                        ui.add(
                            egui::ProgressBar::new(self.progress)
                                .desired_width(ui.available_width())
                                .desired_height(16.0)
                                .fill(accent)
                                .show_percentage(),
                        );
                    }
                    Phase::Done => {
                        ui.label(
                            RichText::new(format!("✔ {}", self.status))
                                .size(18.0)
                                .strong()
                                .color(SUCCESS),
                        );
                        ui.add_space(6.0);
                        let line = match self.mode {
                            Mode::Install => format!(
                                "cbrowser {} установлен в {}",
                                install::VERSION,
                                self.install_path
                            ),
                            Mode::Uninstall => {
                                "Ярлыки, запись в системе и файлы приложения удалены.".to_string()
                            }
                        };
                        ui.label(RichText::new(line).size(13.5));
                        if let Some(err) = &self.launch_error {
                            ui.add_space(6.0);
                            ui.label(RichText::new(err).size(13.0).color(DANGER));
                        }
                    }
                    Phase::Failed(err) => {
                        ui.label(RichText::new("Не удалось выполнить операцию").size(17.0).strong().color(DANGER));
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(13.5));
                    }
                }
            });
    }
}

impl SetupApp {
    fn buttons_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            match &self.phase {
                Phase::Ready => match self.mode {
                    Mode::Install => {
                        let label = self.install_verb();
                        if primary_button(ui, &label, ACCENT, true).clicked() {
                            self.start_install(ctx);
                        }
                        if secondary_button(ui, "Отмена").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    Mode::Uninstall => {
                        if primary_button(ui, "Удалить", DANGER, true).clicked() {
                            self.start_uninstall(ctx);
                        }
                        if secondary_button(ui, "Отмена").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                },
                Phase::Working => {
                    ui.add_enabled(
                        false,
                        egui::Button::new(RichText::new("Подождите…").size(15.0))
                            .min_size(egui::vec2(170.0, 38.0)),
                    );
                }
                Phase::Done => match self.mode {
                    Mode::Install => {
                        if secondary_button(ui, "Закрыть").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if primary_button(ui, "Запустить cbrowser", ACCENT, true).clicked() {
                            if let Err(e) = install::launch_installed() {
                                self.launch_error = Some(e);
                            }
                        }
                    }
                    Mode::Uninstall => {
                        if primary_button(ui, "Закрыть", ACCENT, true).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                },
                Phase::Failed(_) => {
                    if secondary_button(ui, "Закрыть").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if primary_button(ui, "Повторить", ACCENT, true).clicked() {
                        self.phase = Phase::Ready;
                        self.progress = 0.0;
                        self.status.clear();
                    }
                }
            }
        });
    }
}

fn primary_button(ui: &mut Ui, label: &str, fill: Color32, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(15.0).color(Color32::WHITE))
        .fill(fill)
        .corner_radius(8.0)
        .min_size(egui::vec2(170.0, 38.0));
    ui.add_enabled(enabled, btn)
}

fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(15.0))
            .corner_radius(8.0)
            .min_size(egui::vec2(110.0, 38.0)),
    )
}
