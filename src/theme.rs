//! Detecta el tema claro/oscuro y el color de acento del sistema (GNOME / Zorin)
//! y construye un estilo visual parecido al Explorador de Windows 11.

use eframe::egui::{self, Color32, Rounding, Stroke};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SystemTheme {
    pub dark: bool,
    pub accent: Option<Color32>,
}

fn gsettings(key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_string(),
    )
}

fn accent_from_name(name: &str) -> Option<Color32> {
    let n = name.to_lowercase();
    // Colores de acento de GNOME 47+
    let gnome = [
        ("blue", Color32::from_rgb(0x35, 0x84, 0xe4)),
        ("teal", Color32::from_rgb(0x21, 0x90, 0xa4)),
        ("green", Color32::from_rgb(0x3a, 0x94, 0x4a)),
        ("yellow", Color32::from_rgb(0xc8, 0x88, 0x00)),
        ("orange", Color32::from_rgb(0xed, 0x5b, 0x00)),
        ("red", Color32::from_rgb(0xe6, 0x2d, 0x42)),
        ("pink", Color32::from_rgb(0xd5, 0x61, 0x99)),
        ("purple", Color32::from_rgb(0x91, 0x41, 0xac)),
        ("slate", Color32::from_rgb(0x6f, 0x83, 0x96)),
    ];
    for (k, c) in gnome {
        if n == k {
            return Some(c);
        }
    }
    None
}

fn accent_from_gtk_theme(theme: &str) -> Option<Color32> {
    // Temas de Zorin OS: ZorinBlue-Dark, ZorinGreen-Light, etc.
    let t = theme.to_lowercase();
    if !t.starts_with("zorin") {
        return None;
    }
    let table = [
        ("blue", Color32::from_rgb(0x15, 0xa6, 0xf0)),
        ("green", Color32::from_rgb(0x2e, 0xb3, 0x98)),
        ("grey", Color32::from_rgb(0x7a, 0x8a, 0x99)),
        ("orange", Color32::from_rgb(0xf0, 0x8c, 0x2c)),
        ("purple", Color32::from_rgb(0x86, 0x62, 0xc7)),
        ("red", Color32::from_rgb(0xe6, 0x3e, 0x48)),
    ];
    for (k, c) in table {
        if t.contains(k) {
            return Some(c);
        }
    }
    None
}

/// Lee un valor del portal de escritorio de freedesktop (funciona en GNOME, KDE, Cinnamon,
/// Budgie y otros que tengan xdg-desktop-portal).
fn portal(key: &str) -> Option<String> {
    let out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            key,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// 1 = oscuro, 2 = claro, 0 = sin preferencia
fn portal_scheme() -> Option<u32> {
    let s = portal("color-scheme")?;
    let n = s.split("uint32").nth(1)?.trim().trim_start_matches(' ');
    n.chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

/// El portal entrega el acento como (r, g, b) con valores de 0 a 1
fn portal_accent() -> Option<Color32> {
    let s = portal("accent-color")?;
    let inner = s.rsplit('(').next()?.split(')').next()?;
    let v: Vec<f32> = inner
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    if v.len() == 3 && v.iter().all(|x| (0.0..=1.0).contains(x)) {
        let c = |x: f32| (x * 255.0).round() as u8;
        Some(Color32::from_rgb(c(v[0]), c(v[1]), c(v[2])))
    } else {
        None
    }
}

/// KDE Plasma: ~/.config/kdeglobals
fn kde() -> (Option<bool>, Option<Color32>) {
    let Some(text) =
        dirs::config_dir().and_then(|d| std::fs::read_to_string(d.join("kdeglobals")).ok())
    else {
        return (None, None);
    };
    let mut dark = None;
    let mut accent = None;
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("ColorScheme=") {
            dark = Some(v.to_lowercase().contains("dark"));
        }
        if let Some(v) = l.strip_prefix("AccentColor=") {
            let p: Vec<u8> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() >= 3 {
                accent = Some(Color32::from_rgb(p[0], p[1], p[2]));
            }
        }
    }
    (dark, accent)
}

/// XFCE: el nombre del tema GTK en xfconf
fn xfce_theme() -> Option<String> {
    let out = Command::new("xfconf-query")
        .args(["-c", "xsettings", "-p", "/Net/ThemeName"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn detect() -> SystemTheme {
    // Windows: modo oscuro y color de énfasis de Configuración → Personalización → Colores
    if crate::sys::IS_WINDOWS {
        return SystemTheme {
            dark: crate::sys::windows_dark_mode().unwrap_or(false),
            accent: crate::sys::windows_accent().map(|(r, g, b)| Color32::from_rgb(r, g, b)),
        };
    }
    let gtk_theme = gsettings("gtk-theme").unwrap_or_default();
    let (kde_dark, kde_accent) = kde();
    let dark = match portal_scheme() {
        Some(1) => true,
        Some(2) => false,
        _ => {
            let scheme = gsettings("color-scheme").unwrap_or_default();
            if scheme == "prefer-dark" {
                true
            } else if scheme == "prefer-light" {
                false
            } else if let Some(d) = kde_dark {
                d
            } else if let Some(t) = xfce_theme() {
                t.to_lowercase().contains("dark")
            } else {
                gtk_theme.to_lowercase().contains("dark")
            }
        }
    };
    let accent = portal_accent()
        .or_else(|| gsettings("accent-color").and_then(|a| accent_from_name(&a)))
        .or(kde_accent)
        .or_else(|| accent_from_gtk_theme(&gtk_theme));
    SystemTheme { dark, accent }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lee_respuestas_del_portal() {
        let s = "(<<uint32 1>>,)";
        let n: u32 = s
            .split("uint32")
            .nth(1)
            .unwrap()
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap();
        assert_eq!(n, 1);
        let a = "(<<(0.207, 0.517, 0.894)>>,)";
        let inner = a.rsplit('(').next().unwrap().split(')').next().unwrap();
        let v: Vec<f32> = inner
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        assert_eq!(v.len(), 3);
    }
}

/// Vigila el tema del sistema cada 2 segundos en segundo plano.
pub fn spawn_watcher(ctx: egui::Context) -> Arc<Mutex<SystemTheme>> {
    let state = Arc::new(Mutex::new(detect()));
    let s2 = state.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let t = detect();
            let changed = {
                let mut g = s2.lock().unwrap();
                let c = *g != t;
                *g = t;
                c
            };
            if changed {
                ctx.request_repaint();
            }
        }
    });
    state
}

#[derive(Clone)]
pub struct Palette {
    pub dark: bool,
    pub accent: Color32,
    pub text_dim: Color32,
    pub sidebar: Color32,
    pub content: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub header_text: Color32,
    pub border: Color32,
}

pub fn palette(dark: bool, accent: Option<Color32>) -> Palette {
    if dark {
        let accent = accent.unwrap_or(Color32::from_rgb(0x4c, 0xc2, 0xff));
        Palette {
            dark,
            accent,
            text_dim: Color32::from_gray(160),
            sidebar: Color32::from_rgb(0x20, 0x20, 0x20),
            content: Color32::from_rgb(0x19, 0x19, 0x19),
            hover: Color32::from_rgb(0x2d, 0x2d, 0x2d),
            selected: blend(Color32::from_rgb(0x19, 0x19, 0x19), accent, 0.30),
            header_text: Color32::from_gray(225),
            border: Color32::from_gray(55),
        }
    } else {
        let accent = accent.unwrap_or(Color32::from_rgb(0x00, 0x67, 0xc0));
        Palette {
            dark,
            accent,
            text_dim: Color32::from_gray(95),
            sidebar: Color32::from_rgb(0xf3, 0xf3, 0xf3),
            content: Color32::WHITE,
            hover: Color32::from_rgb(0xe8, 0xee, 0xf6),
            selected: blend(Color32::WHITE, accent, 0.22),
            header_text: Color32::from_gray(30),
            border: Color32::from_gray(222),
        }
    }
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.content;
    v.window_fill = if p.dark {
        Color32::from_rgb(0x2b, 0x2b, 0x2b)
    } else {
        Color32::from_rgb(0xfb, 0xfb, 0xfb)
    };
    v.extreme_bg_color = if p.dark {
        Color32::from_rgb(0x2a, 0x2a, 0x2a)
    } else {
        Color32::WHITE
    };
    v.faint_bg_color = if p.dark {
        Color32::from_rgb(0x1e, 0x1e, 0x1e)
    } else {
        Color32::from_rgb(0xfa, 0xfa, 0xfb)
    };
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.hyperlink_color = p.accent;
    v.window_rounding = Rounding::same(8.0);
    v.menu_rounding = Rounding::same(6.0);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = Rounding::same(4.0);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.active.weak_bg_fill = p.selected;
    v.widgets.active.bg_fill = p.selected;
    v.widgets.inactive.weak_bg_fill = if p.dark {
        Color32::from_rgb(0x2d, 0x2d, 0x2d)
    } else {
        Color32::from_rgb(0xfd, 0xfd, 0xfd)
    };
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.open.weak_bg_fill = p.hover;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.menu_margin = egui::Margin::same(6.0);
        s.interaction.selectable_labels = false;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        s.text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
    });
}

/// Usa la fuente de interfaz del sistema (la que devuelve fontconfig) para que el
/// programa se vea como el resto del escritorio.
pub fn load_system_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let file = if crate::sys::IS_WINDOWS {
        // Segoe UI, la fuente de Windows 11
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        Some(format!("{root}\\Fonts\\segoeui.ttf"))
    } else {
        Command::new("fc-match")
            .args(["-f", "%{file}", "sans-serif:style=Regular"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    };
    if let Some(file) = file {
        let lower = file.to_lowercase();
        if (lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc"))
            && let Ok(bytes) = std::fs::read(&file)
        {
            fonts
                .font_data
                .insert("system".into(), egui::FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.insert(0, "system".into());
            }
        }
    }
    ctx.set_fonts(fonts);
}
