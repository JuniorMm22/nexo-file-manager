//! Icono de la aplicación: dos versiones (tema claro y tema oscuro) dibujadas en SVG.
//! El icono de la ventana y el del menú de aplicaciones cambian solos con el tema del sistema.

use eframe::egui;
#[cfg(unix)]
use std::path::PathBuf;

pub const SVG_LIGHT: &str = include_str!("../assets/icon-light.svg");
pub const SVG_DARK: &str = include_str!("../assets/icon-dark.svg");

pub fn svg(dark: bool) -> &'static str {
    if dark { SVG_DARK } else { SVG_LIGHT }
}

/// Convierte el SVG en una imagen RGBA del tamaño pedido.
pub fn render_rgba(dark: bool, size: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg(dark), &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let s = size as f32 / tree.size().width().max(tree.size().height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(s, s),
        &mut pixmap.as_mut(),
    );
    // egui espera colores sin premultiplicar
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(out)
}

pub fn window_icon(dark: bool) -> Option<egui::IconData> {
    let size = 256;
    render_rgba(dark, size).map(|rgba| egui::IconData {
        rgba,
        width: size,
        height: size,
    })
}

#[cfg(unix)]
fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

#[cfg(unix)]
fn user_icon_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| {
        d.join("icons/hicolor/scalable/apps")
            .join(format!("{}.svg", crate::APP_ID))
    })
}

/// Pone en ~/.local/share/icons la versión del icono que corresponde al tema actual.
/// Ese icono tiene prioridad sobre el del sistema, así que el menú de aplicaciones y el dock
/// muestran la versión clara u oscura según el tema.
/// El icono del menú de aplicaciones cambia con el tema (solo en Linux; en Windows va dentro del .exe)
#[cfg(windows)]
pub fn install_user_icon(_dark: bool) {}

#[cfg(unix)]
pub fn install_user_icon(dark: bool) {
    if in_flatpak() {
        return;
    }
    let Some(path) = user_icon_path() else { return };
    let want = svg(dark);
    if std::fs::read_to_string(&path)
        .map(|s| s == want)
        .unwrap_or(false)
    {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&path, want).is_ok() {
        // Cambiar la fecha de la carpeta del tema avisa a GNOME de que hay iconos nuevos
        if let Some(theme_dir) = dirs::data_dir().map(|d| d.join("icons/hicolor"))
            && let Ok(f) = std::fs::File::open(&theme_dir)
        {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_dos_iconos_se_dibujan() {
        for dark in [false, true] {
            let px = render_rgba(dark, 64).expect("el SVG debe poder dibujarse");
            assert_eq!(px.len(), 64 * 64 * 4);
            // Debe tener partes visibles (no todo transparente)
            assert!(px.chunks(4).filter(|p| p[3] > 200).count() > 1000);
        }
    }

    /// Genera assets/icon.ico (el icono del .exe y del instalador de Windows) a partir del SVG.
    /// Para regenerarlo: cargo test genera_icono_windows -- --ignored
    #[test]
    #[ignore]
    fn genera_icono_windows() {
        use image::ExtendedColorType;
        use image::codecs::ico::{IcoEncoder, IcoFrame};
        let mut frames = Vec::new();
        for size in [16u32, 24, 32, 48, 64, 128, 256] {
            let px = render_rgba(false, size).unwrap();
            frames.push(IcoFrame::as_png(&px, size, size, ExtendedColorType::Rgba8).unwrap());
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.ico");
        let f = std::fs::File::create(path).unwrap();
        IcoEncoder::new(f).encode_images(&frames).unwrap();
    }
}
