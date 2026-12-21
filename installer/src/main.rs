#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod ui;

use ui::{Mode, SetupApp};

fn has_arg(args: &[String], names: &[&str]) -> bool {
    args.iter()
        .any(|a| names.iter().any(|n| a.eq_ignore_ascii_case(n)))
}

fn run_gui(mode: Mode) -> eframe::Result {
    let title = match mode {
        Mode::Install => "Установка cbrowser",
        Mode::Uninstall => "Удаление cbrowser",
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([640.0, 470.0])
            .with_min_inner_size([640.0, 470.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_title(title)
            .with_app_id("cbrowser-setup"),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| Ok(Box::new(SetupApp::new(cc, mode)))),
    )
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silent = has_arg(&args, &["--silent", "-s", "/s", "--quiet"]);
    let uninstall = has_arg(&args, &["--uninstall"]);
    let from_temp = has_arg(&args, &["--from-temp"]);

    if uninstall {
        if !from_temp {
            // Перезапускаемся из временной папки, чтобы можно было удалить и сам uninstall.exe.
            if install::relaunch_uninstall_from_temp(silent).is_err() {
                std::process::exit(1);
            }
            return Ok(());
        }
        if silent {
            let mut report = |_: u8, _: &str| {};
            let opts = install::UninstallOptions::default();
            let code = match install::uninstall(&opts, &mut report) {
                Ok(()) => 0,
                Err(_) => 1,
            };
            install::schedule_self_delete();
            std::process::exit(code);
        }
        return run_gui(Mode::Uninstall);
    }

    if silent {
        // Тихая установка или обновление — без окна.
        let mut report = |_: u8, _: &str| {};
        let opts = install::InstallOptions::default();
        let code = match install::install(&opts, &mut report) {
            Ok(()) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }

    run_gui(Mode::Install)
}
