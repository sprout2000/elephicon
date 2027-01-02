// Prevents an additional console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icns;
mod ico;
mod input;
mod locales;
mod menu;
mod raster;
mod resample;
mod sandbox;
mod settings;
mod svg;

use std::fs;
use std::path::Path;

use serde::Serialize;
use tauri::webview::PageLoadEvent;
use tauri::{
    App, AppHandle, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;

use locales::{find_language, Translator};
use sandbox::Allocator;
use settings::Store;

#[global_allocator]
static ALLOCATOR: Allocator = Allocator::new();

#[derive(Serialize)]
struct Converted {
    filename: String,
    desktop: bool,
}

/// Creates an ICO or ICNS file from the image file at `filepath`.
#[tauri::command(async)]
fn convert(
    app: AppHandle,
    store: State<Store>,
    filepath: &Path,
    ico: bool,
) -> Result<Converted, String> {
    let ico = input::forced_target(filepath).unwrap_or(ico);
    let settings = store.get();
    let create = || {
        let image = input::read(filepath)?;
        let (output, extension) = if ico {
            let ico = ico::create(&image, settings.quality(), settings.bmp)?;
            (ico, "ico")
        } else {
            (icns::create(&image, settings.quality())?, "icns")
        };

        let stem = filepath.file_stem().unwrap_or_default().to_string_lossy();
        let filename = format!("{stem}.{extension}");
        let path = if settings.desktop {
            let desktop = app
                .path()
                .desktop_dir()
                .map_err(|_| "The desktop folder was not found")?;
            desktop.join(&filename)
        } else {
            filepath.with_file_name(&filename)
        };
        fs::write(&path, output).map_err(|e| e.to_string())?;

        log::info!("created: {}", path.display());
        Ok(filename)
    };

    create()
        .map(|filename| Converted {
            filename,
            desktop: settings.desktop,
        })
        .inspect_err(|err: &String| log::error!("Couldn't convert: {err}"))
}

/// Lets the user select an image file.
#[tauri::command(async)]
fn open_dialog(window: WebviewWindow, translator: State<Translator>) -> Option<String> {
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(translator.t("Select an Image File"))
        .add_filter("PNG / SVG / WebP / JPEG", input::EXTENSIONS);
    if let Ok(pictures) = window.path().picture_dir() {
        dialog = dialog.set_directory(pictures);
    }

    Some(dialog.blocking_pick_file()?.to_string())
}

/// Linux has a menu bar instead.
#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn show_context_menu(
    window: WebviewWindow,
    menu: State<tauri::menu::Menu<tauri::Wry>>,
) -> Result<(), String> {
    window.popup_menu(menu.inner()).map_err(|e| e.to_string())
}

fn create_window(app: &App, position: Option<(i32, i32)>) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Elephicon")
        .resizable(false)
        .maximizable(false)
        .center()
        .visible(false)
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = window.show();
            }
        });

    #[cfg(target_os = "macos")]
    let builder = builder
        .inner_size(360.0, 320.0)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    // 400 x 340 including the window frame
    #[cfg(target_os = "windows")]
    let builder = builder.inner_size(384.0, 301.0);
    // The size includes the menu bar. The space above and below the content of
    // the page is the same.
    #[cfg(target_os = "linux")]
    let builder = builder.inner_size(384.0, 294.0 + f64::from(menu_bar_height()));
    // On Linux, it would also be the color of the menu bar.
    #[cfg(not(target_os = "linux"))]
    let builder = builder.background_color(tauri::webview::Color(0, 0x5b, 0xea, 255));

    let window = builder.build()?;

    // The menu is available as the context menu.
    #[cfg(target_os = "windows")]
    window.hide_menu()?;

    if let Some((x, y)) = position {
        // The monitor may have been disconnected.
        if window.monitor_from_point(x.into(), y.into())?.is_some() {
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }

    Ok(())
}

/// Returns the height of a menu bar, which depends on the theme and the font.
#[cfg(target_os = "linux")]
fn menu_bar_height() -> i32 {
    use gtk::prelude::*;

    let menu_bar = gtk::MenuBar::new();
    menu_bar.append(&gtk::MenuItem::with_label("Elephicon"));
    menu_bar.show_all();
    menu_bar.preferred_height().1
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("App starting...");

    let store = Store::load(
        app.path().app_config_dir()?.join("settings.json"),
        &app.path().config_dir()?.join("Elephicon/config.json"),
    );

    let locale = store.get().language.or_else(sys_locale::get_locale);
    let language = find_language(&locale.unwrap_or_default());
    store.set(|settings| settings.language = Some(language.code.into()));
    let translator = Translator::new(language);

    let settings = store.get();
    let menu = menu::create_menu(app.handle(), &translator, &settings)?;
    app.set_menu(menu.clone())?;
    app.on_menu_event(menu::handle_menu_event);

    app.manage(store);
    app.manage(translator);
    #[cfg(not(target_os = "linux"))]
    app.manage(menu);

    create_window(app, settings.position)?;
    Ok(())
}

fn main() {
    if sandbox::run_child(&ALLOCATOR) {
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            convert,
            open_dialog,
            #[cfg(not(target_os = "linux"))]
            show_context_menu
        ])
        .setup(setup)
        .on_window_event(|window, event| {
            if let WindowEvent::Moved(position) = event {
                // Windows moves minimized windows off the screen.
                if !window.is_minimized().unwrap_or(false) {
                    window
                        .state::<Store>()
                        .set(|settings| settings.position = Some((position.x, position.y)));
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building the application")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Store>().save();
            }
        });
}
