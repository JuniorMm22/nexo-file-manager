//! Nexo — Explorador de archivos para Linux escrito en Rust.
//! Copyright (C) 2026 JuniorMm22 — Licencia GPL-3.0-or-later (ver LICENSE).
#![allow(clippy::type_complexity)]
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod apps;
mod config;
mod disks;
mod fsmodel;
mod icon;
mod online;
mod ops;
mod pane;
mod sys;
mod tags;
mod term;
mod theme;
mod thumbs;
mod tools;
mod views;

use eframe::egui;

/// Identificador de la aplicación. Debe coincidir con el nombre del archivo .desktop
/// y del icono para que GNOME (Wayland) muestre el icono correcto en el dock.
pub const APP_ID: &str = "io.github.juniormm22.Nexo";
pub const REPO_URL: &str = "https://github.com/JuniorMm22/nexo-file-manager";
/// En Windows se llama solo «Nexo»: «Explorador de archivos» es el nombre del explorador de Windows
#[cfg(not(windows))]
pub const APP_NAME: &str = "Explorador de archivos";
#[cfg(windows)]
pub const APP_NAME: &str = "Nexo";

fn main() -> eframe::Result<()> {
    config::migrate_old_config();
    // Se puede abrir una carpeta concreta: nexo ~/Descargas
    // (acepta rutas normales o URIs file:// que mandan otras aplicaciones)
    let arg1 = std::env::args().nth(1);
    if matches!(arg1.as_deref(), Some("--version") | Some("-v")) {
        println!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let start = arg1.map(|a| {
        if a == "--descargas" {
            dirs::download_dir()
                .map(|d| d.display().to_string())
                .unwrap_or(a)
        } else {
            a
        }
    });
    let start = start
        .map(|a| match a.strip_prefix("file://") {
            Some(rest) => std::path::PathBuf::from(ops::percent_decode(rest)),
            None => std::path::PathBuf::from(a),
        })
        .filter(|p| p.exists());
    let dark = theme::detect().dark;
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id(APP_ID)
        .with_inner_size([1280.0, 780.0])
        .with_min_inner_size([720.0, 420.0])
        .with_drag_and_drop(true);
    if let Some(ic) = icon::window_icon(dark) {
        viewport = viewport.with_icon(ic);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: renderer(),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::ExploraApp::new(cc, start)))),
    )
}

/// Cómo se dibuja la ventana: OpenGL en Linux. En Windows, DirectX si el equipo puede usarlo
/// y si no (equipos sin tarjeta gráfica, algunos escritorios remotos), OpenGL.
/// Con la variable NEXO_RENDERER=gl se puede forzar OpenGL.
fn renderer() -> eframe::Renderer {
    #[cfg(windows)]
    {
        let forced_gl = std::env::var("NEXO_RENDERER")
            .map(|v| v.eq_ignore_ascii_case("gl"))
            .unwrap_or(false);
        if !forced_gl && directx_available() {
            return eframe::Renderer::Wgpu;
        }
    }
    eframe::Renderer::Glow
}

#[cfg(windows)]
fn directx_available() -> bool {
    use eframe::wgpu;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).is_some()
}
