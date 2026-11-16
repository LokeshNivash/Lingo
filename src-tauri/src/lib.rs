mod armed;
mod capture;
mod autostart;
mod detect;
mod flow;
mod hotkey;
mod keys;
mod lang;
mod offline;
mod pack;
mod platform;
mod popup;
mod provider;
mod settings;
mod translate;
mod tray;
mod widget;

/// `lingo --set-key <google|claude>`: read an API key from stdin into the OS keychain.
fn cli_set_key(provider: &str) -> ! {
    let mut key = String::new();
    let _ = std::io::stdin().read_line(&mut key);
    let ok = !key.trim().is_empty() && keys::set(provider, &key);
    eprintln!("{}", if ok { "key saved to the OS keychain" } else { "failed: use `--set-key google|claude` with the key on stdin" });
    std::process::exit(if ok { 0 } else { 1 })
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--set-key" {
        cli_set_key(&args[2]);
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(platform::macos::plugin());
    builder
        .plugin(hotkey::plugin())
        .manage(widget::DragState::default())
        .manage(widget::Captured::default())
        .manage(popup::PopupState::default())
        .manage(armed::ArmedState::default())
        .manage(capture::CaptureState::default())
        .on_menu_event(|app, ev| tray::on_menu_event(app, ev.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            widget::widget_drag_start,
            widget::widget_drag_move,
            widget::widget_drag_end,
            widget::widget_click,
            settings::get_settings,
            settings::get_theme,
            settings::set_setting,
            settings::set_hotkey,
            settings::set_autostart,
            settings::welcome_done,
            translate::translate_selection,
            translate::swap_translation,
            lang::languages,
            popup::popup_data,
            popup::popup_fit,
            popup::popup_close,
            translate::has_api_key,
            translate::set_api_key,
            translate::delete_api_key,
            widget::widget_menu,
            pack::pack_status,
            pack::pack_download,
            pack::pack_cancel,
            pack::pack_delete,
            capture::capture_cancel,
            capture::capture_finish,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory); // no Dock icon
            widget::create(app.handle())?;
            tray::setup(app.handle())?;
            hotkey::register_saved(app.handle());
            // Keychain existence check can block: keep it off the startup path.
            let h = app.handle().clone();
            std::thread::spawn(move || settings::maybe_welcome(&h));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Lingo");
}
