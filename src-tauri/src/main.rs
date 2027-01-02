// Prevents an additional console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod locales;
mod menu;
mod png2icons;
mod settings;
mod svg;

use std::fs;
use std::path::Path;

use serde::Serialize;
use tauri::menu::Menu;
use tauri::webview::{Color, PageLoadEvent};
use tauri::{
    App, AppHandle, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_dialog::DialogExt;

use locales::{find_language, Translator};
use png2icons::Image;
use settings::Store;

#[derive(Serialize)]
struct Converted {
    filename: String,
    desktop: bool,
}

/// Creates an ICO or ICNS file from the PNG or SVG file at `filepath`.
#[tauri::command(async)]
fn convert(
    app: AppHandle,
    store: State<Store>,
    filepath: &Path,
    ico: bool,
) -> Result<Converted, String> {
    let mime = mime_guess::from_path(filepath).first();
    let is_svg = match mime.as_ref().map(|mime| mime.essence_str()) {
        Some("image/png") => false,
        Some("image/svg+xml") => true,
        format => {
            let format = format.unwrap_or("Unknown");
            return Err(format!("Unsupported format: {format}"));
        }
    };

    let settings = store.get();
    let create = || {
        let input = fs::read(filepath).map_err(|e| e.to_string())?;
        let image = if is_svg {
            svg::render(&input, filepath.parent())?
        } else {
            Image::decode_png(&input)?
        };
        let (output, extension) = if ico {
            let ico = png2icons::create_ico(image, settings.quality(), settings.bmp)?;
            (ico, "ico")
        } else {
            (png2icons::create_icns(image, settings.quality())?, "icns")
        };

        let stem = filepath.file_stem().unwrap_or_default().to_string_lossy();
        let filename = format!("{stem}.{extension}");
        let path = if settings.desktop {
            let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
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

/// Lets the user select a PNG or SVG file.
#[tauri::command(async)]
fn open_dialog(window: WebviewWindow, translator: State<Translator>) -> Option<String> {
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(translator.t("Select a PNG or SVG File"))
        .add_filter("PNG / SVG", &["png", "svg"]);
    if let Ok(pictures) = window.path().picture_dir() {
        dialog = dialog.set_directory(pictures);
    }

    Some(dialog.blocking_pick_file()?.to_string())
}

#[tauri::command]
fn show_context_menu(window: WebviewWindow, menu: State<Menu<Wry>>) -> Result<(), String> {
    window.popup_menu(menu.inner()).map_err(|e| e.to_string())
}

fn create_window(app: &App, position: Option<(i32, i32)>) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Elephicon")
        .resizable(false)
        .maximizable(false)
        .background_color(Color(0, 0x5b, 0xea, 255))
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
    // 400 x 340 including the window frame on Windows
    #[cfg(not(target_os = "macos"))]
    let builder = builder.inner_size(384.0, 301.0);

    let window = builder.build()?;

    // The menu is available as the context menu.
    #[cfg(not(target_os = "macos"))]
    window.hide_menu()?;

    if let Some((x, y)) = position {
        // The monitor may have been disconnected.
        if window.monitor_from_point(x.into(), y.into())?.is_some() {
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }

    Ok(())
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
    app.manage(menu);

    create_window(app, settings.position)?;
    Ok(())
}

fn main() {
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
