//! The application menu, which is also the context menu of the window, except on
//! Linux.

use tauri::menu::{
    AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;

use crate::locales::{Translator, LANGUAGES};
use crate::settings::{Settings, Store};

const SUPPORT_URL: &str = "https://github.com/sprout2000/elephicon/#readme";
// Tauri leaves it out of the config of the running app.
const COPYRIGHT: &str = "© 2020-present sprout2000";

/// Menu items that behave like radio buttons. Their IDs are "{group}:{value}".
struct RadioItems(Vec<CheckMenuItem<Wry>>);

pub fn create_menu(
    app: &AppHandle,
    t: &Translator,
    settings: &Settings,
) -> tauri::Result<Menu<Wry>> {
    let mut radio_items = Vec::new();
    let mut radio_menu = |label: &str, items: &[(String, &str, bool)]| {
        let submenu = Submenu::new(app, label, true)?;
        for (id, label, checked) in items {
            let item = CheckMenuItem::with_id(app, id, label, true, *checked, None::<&str>)?;
            submenu.append(&item)?;
            radio_items.push(item);
        }
        tauri::Result::Ok(submenu)
    };

    let quality = radio_menu(
        t.t("Quality"),
        &["Low", "Medium", "High"]
            .iter()
            .zip(0..)
            .map(|(label, i)| (format!("quality:{i}"), t.t(label), settings.quality == i))
            .collect::<Vec<_>>(),
    )?;
    let ico = radio_menu(
        "ICO",
        &[
            (
                "bmp:true".into(),
                t.t("Use BMP format for the smaller icon sizes"),
                settings.bmp,
            ),
            (
                "bmp:false".into(),
                t.t("Use PNG for each icon in the created ICO file"),
                !settings.bmp,
            ),
        ],
    )?;
    let destination = radio_menu(
        t.t("Destination"),
        &[
            ("desktop:true".into(), t.t("Desktop"), settings.desktop),
            (
                "desktop:false".into(),
                t.t("Same folder as the input files"),
                !settings.desktop,
            ),
        ],
    )?;
    let language = radio_menu(
        t.t("Language"),
        &LANGUAGES
            .iter()
            .map(|l| {
                let checked = settings.language.as_deref() == Some(l.code);
                (format!("language:{}", l.code), l.label, checked)
            })
            .collect::<Vec<_>>(),
    )?;
    app.manage(RadioItems(radio_items));

    let separator = PredefinedMenuItem::separator(app)?;
    let open = MenuItem::with_id(app, "open", t.t("Open..."), true, Some("CmdOrCtrl+O"))?;
    let support = MenuItem::with_id(app, "support", t.t("Support URL..."), true, None::<&str>)?;
    let settings = Submenu::with_items(
        app,
        t.t("Settings"),
        true,
        &[&quality, &ico, &destination, &language],
    )?;

    if cfg!(target_os = "macos") {
        let metadata = AboutMetadata {
            name: Some("Elephicon".into()),
            version: Some(app.package_info().version.to_string()),
            copyright: Some(COPYRIGHT.into()),
            ..Default::default()
        };
        let app_menu = Submenu::with_items(
            app,
            "Elephicon",
            true,
            &[
                &PredefinedMenuItem::about(app, Some(t.t("About Elephicon")), Some(metadata))?,
                &separator,
                &PredefinedMenuItem::hide(app, Some(t.t("Hide Elephicon")))?,
                &PredefinedMenuItem::hide_others(app, Some(t.t("Hide Others")))?,
                &PredefinedMenuItem::show_all(app, Some(t.t("Show All")))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::quit(app, Some(t.t("Quit Elephicon")))?,
            ],
        )?;
        let close = PredefinedMenuItem::close_window(app, Some(t.t("Close")))?;
        let file = Submenu::with_items(
            app,
            t.t("File"),
            true,
            &[&open, &PredefinedMenuItem::separator(app)?, &close],
        )?;
        let help = Submenu::with_items(app, t.t("Help"), true, &[&support])?;

        Menu::with_items(app, &[&app_menu, &file, &settings, &help])
    } else {
        let shortcut = if cfg!(target_os = "linux") {
            "Ctrl+Q"
        } else {
            "Alt+F4"
        };
        let quit = MenuItem::with_id(app, "quit", t.t("Quit Elephicon"), true, Some(shortcut))?;
        let about = MenuItem::with_id(app, "about", t.t("About Elephicon"), true, Some("Ctrl+I"))?;
        let file = Submenu::with_items(app, t.t("File"), true, &[&open, &separator, &quit])?;
        let help = Submenu::with_items(
            app,
            t.t("Help"),
            true,
            &[&about, &PredefinedMenuItem::separator(app)?, &support],
        )?;

        Menu::with_items(app, &[&file, &settings, &help])
    }
}

pub fn handle_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();

    match id {
        // The web page opens the dialog, unless it is busy.
        "open" => {
            if let Err(err) = app.emit("menu-open", ()) {
                log::error!("Couldn't send the menu event: {err}");
            }
        }
        "about" => show_about(app),
        "support" => {
            if let Err(err) = app.opener().open_url(SUPPORT_URL, None::<&str>) {
                log::error!("Couldn't open the support URL: {err}");
            }
        }
        "quit" => app.exit(0),
        _ => {
            if let Some((group, value)) = id.split_once(':') {
                select(app, group, value);
            }
        }
    }
}

fn select(app: &AppHandle, group: &str, value: &str) {
    for item in &app.state::<RadioItems>().0 {
        if let Some((item_group, item_value)) = item.id().as_ref().split_once(':') {
            if item_group == group {
                let _ = item.set_checked(item_value == value);
            }
        }
    }

    let store = app.state::<Store>();
    let old = store.get();
    store.set(|settings| match group {
        "quality" => settings.quality = value.parse().unwrap_or(2),
        "bmp" => settings.bmp = value == "true",
        "desktop" => settings.desktop = value == "true",
        "language" => settings.language = Some(value.into()),
        _ => {}
    });
    store.save();

    if store.get().language != old.language {
        confirm_restart(app);
    }
}

fn confirm_restart(app: &AppHandle) {
    let message = app.state::<Translator>().t("Warning").to_string();
    let app = app.clone();

    dialog_message(&app.clone(), message)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "OK".into(),
            "Later".into(),
        ))
        .show(move |ok| {
            if ok {
                app.request_restart();
            }
        });
}

fn show_about(app: &AppHandle) {
    // Set by scripts/build.js
    let build = option_env!("ELEPHICON_BUILD_NUMBER")
        .map(|number| format!("build {number}, "))
        .unwrap_or_default();
    let message = format!(
        "Elephicon v{} ({build}Tauri v{})\n\n{COPYRIGHT}",
        app.package_info().version,
        tauri::VERSION,
    );
    dialog_message(app, message).show(|_| {});
}

fn dialog_message(
    app: &AppHandle,
    message: String,
) -> tauri_plugin_dialog::MessageDialogBuilder<Wry> {
    let dialog = app.dialog().message(message).title("Elephicon");
    match app.get_webview_window("main") {
        Some(window) => dialog.parent(&window),
        None => dialog,
    }
}
