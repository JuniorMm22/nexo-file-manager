//! Panel lateral: lugares, discos y cuentas en línea.

use super::*;
use crate::online::{self, Account};
use crate::tags::{self};
use eframe::egui::{
    self, Align2, Color32, FontId, Id, RichText, Rounding, Sense, Stroke, pos2, vec2,
};
use std::path::{Path, PathBuf};

// ================================================================ barra lateral

impl ExploraApp {
    pub(super) fn ui_sidebar(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let pal_sidebar = self.pal.sidebar;
        egui::SidePanel::left("sidebar")
            .resizable(true)
            .default_width(220.0)
            .width_range(150.0..=380.0)
            .frame(egui::Frame::none().fill(pal_sidebar).inner_margin(egui::Margin::symmetric(8.0, 8.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let current = self.pane().path.clone();
                    let ai = self.active_index();

                    section(ui, "⭐ Acceso rápido", self.pal.text_dim);
                    let favs = self.cfg.favorites.clone();
                    for f in favs {
                        let label = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(f.display().to_string());
                        let icon = place_icon(&f);
                        let r = self.place(ui, icon, &label, &f, &current, None);
                        if r.clicked() {
                            actions.push(Action::Navigate(ai, f.clone()));
                        }
                        if r.middle_clicked() {
                            actions.push(Action::NewTab(f.clone()));
                        }
                        r.context_menu(|ui| {
                            if ui.button("Abrir en pestaña nueva").clicked() {
                                actions.push(Action::NewTab(f.clone()));
                                ui.close_menu();
                            }
                            if self.cfg.dual && ui.button("Abrir en el otro panel").clicked() {
                                actions.push(Action::OpenInOther(f.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Desanclar de Acceso rápido").clicked() {
                                actions.push(Action::Unpin(f.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                    ui.add_space(8.0);
                    section(ui, "💻 Este equipo", self.pal.text_dim);
                    let mut places: Vec<(&str, String, PathBuf)> = Vec::new();
                    if let Some(h) = dirs::home_dir() {
                        places.push(("🏠", "Carpeta personal".into(), h));
                    }
                    for (icon, d) in [
                        ("🖥", dirs::desktop_dir()),
                        ("📄", dirs::document_dir()),
                        ("⬇", dirs::download_dir()),
                        ("🖼", dirs::picture_dir()),
                        ("🎵", dirs::audio_dir()),
                        ("🎬", dirs::video_dir()),
                    ] {
                        if let Some(d) = d.filter(|d| d.is_dir() && Some(d) != dirs::home_dir().as_ref()) {
                            let l = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            places.push((icon, l, d));
                        }
                    }
                    if let Some(t) = trash_files_dir() {
                        let _ = std::fs::create_dir_all(&t);
                        places.push(("🗑", "Papelera".into(), t));
                    }
                    // En Windows la papelera de reciclaje se abre en el Explorador
                    let recycle_bin = PathBuf::from("shell:RecycleBinFolder");
                    if crate::sys::IS_WINDOWS {
                        places.push(("🗑", "Papelera de reciclaje".into(), recycle_bin.clone()));
                    }
                    for (icon, label, path) in places {
                        let r = self.place(ui, icon, &label, &path, &current, None);
                        if path == recycle_bin {
                            if r.clicked()
                                && let Err(e) = crate::sys::open_recycle_bin()
                            {
                                self.toast(e, true);
                            }
                            continue;
                        }
                        if r.clicked() {
                            actions.push(Action::Navigate(ai, path.clone()));
                        }
                        if r.middle_clicked() {
                            actions.push(Action::NewTab(path.clone()));
                        }
                        r.context_menu(|ui| {
                            if ui.button("Abrir en pestaña nueva").clicked() {
                                actions.push(Action::NewTab(path.clone()));
                                ui.close_menu();
                            }
                            if !self.cfg.favorites.contains(&path) && ui.button("Anclar a Acceso rápido").clicked() {
                                actions.push(Action::Pin(path.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                    ui.add_space(8.0);
                    section(ui, "☁ Cuentas en línea", self.pal.text_dim);
                    // Las cuentas que el sistema no puede abrir (p. ej. Google en GNOME 50) no se muestran
                    let accounts: Vec<Account> = self.accounts.iter().filter(|a| a.path.is_some() || a.uri.is_some()).cloned().collect();
                    if accounts.is_empty() {
                        let hint = if crate::sys::IS_WINDOWS {
                            "Instala OneDrive, Google Drive para escritorio o Dropbox y aparecerán aquí."
                        } else {
                            "Agrega Google o Microsoft en Configuración → Cuentas en línea."
                        };
                        ui.label(RichText::new(hint).small().color(self.pal.text_dim));
                    }
                    for (k, acc) in accounts.iter().enumerate() {
                        let r = self.account_row(ui, acc, &current, k);
                        if r.clicked() {
                            match &acc.path {
                                Some(p) => actions.push(Action::Navigate(ai, p.clone())),
                                None if acc.uri.is_some() => self.start_mount(ai, acc.clone()),
                                None if acc.provider == online::Provider::Google => self.toast(
                                    "GNOME 50 (Fedora 44+) ya no permite abrir Google Drive desde Cuentas en línea.\nMonta tu Drive con rclone en ~/GoogleDrive y aparecerá aquí (pasos en el README).",
                                    true,
                                ),
                                None => self.toast("Esta cuenta no tiene archivos disponibles en este sistema", true),
                            }
                        }
                        if let Some(p) = &acc.path {
                            let p = p.clone();
                            r.context_menu(|ui| {
                                if ui.button("Abrir en pestaña nueva").clicked() {
                                    actions.push(Action::NewTab(p.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Copiar ruta").clicked() {
                                    actions.push(Action::CopyPath(vec![p.clone()]));
                                    ui.close_menu();
                                }
                            });
                        }
                    }
                    ui.add_space(8.0);
                    section(ui, "💽 Unidades", self.pal.text_dim);
                    let mounts: Vec<(PathBuf, String, Option<(u64, u64)>, bool)> = self
                        .mounts
                        .iter()
                        .map(|(m, s)| {
                            let label = match self.os_names.get(&m.path).cloned().flatten() {
                                Some(os) => format!("{os} ({})", m.label),
                                None => m.label.clone(),
                            };
                            (m.path.clone(), label, s.as_ref().map(|s| (s.free, s.total)), m.removable)
                        })
                        .collect();
                    for (path, label, space, removable) in mounts {
                        let r = self.place(ui, "💽", &label, &path, &current, space);
                        let mut ejected = false;
                        if removable {
                            let er = egui::Rect::from_center_size(pos2(r.rect.right() - 16.0, r.rect.top() + 15.0), vec2(24.0, 22.0));
                            let eresp = ui.interact(er, Id::new(("eject", &path)), Sense::click()).on_hover_text("Expulsar");
                            if eresp.hovered() {
                                ui.painter().rect_filled(er, Rounding::same(4.0), self.pal.hover);
                            }
                            ui.painter().text(er.center(), Align2::CENTER_CENTER, "⏏", FontId::proportional(14.0), self.pal.text_dim);
                            if eresp.clicked() {
                                actions.push(Action::Eject(path.clone()));
                                ejected = true;
                            }
                        }
                        if r.clicked() && !ejected {
                            actions.push(Action::Navigate(ai, path.clone()));
                        }
                        r.context_menu(|ui| {
                            if ui.button("Abrir en pestaña nueva").clicked() {
                                actions.push(Action::NewTab(path.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Abrir terminal aquí").clicked() {
                                actions.push(Action::Terminal(path.clone()));
                                ui.close_menu();
                            }
                            if removable && ui.button("⏏  Expulsar").clicked() {
                                actions.push(Action::Eject(path.clone()));
                                ui.close_menu();
                            }
                            if ui.button("📊  Analizar espacio").clicked() {
                                actions.push(Action::AnalyzeSpace(path.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                    // Particiones sin montar (por ejemplo, la de Zorin): un clic las monta
                    let parts = self.partitions.clone();
                    for p in parts {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                        let busy = self.connecting.as_deref() == Some(p.device.as_str());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, Rounding::same(5.0), self.pal.hover);
                        }
                        ui.painter().text(pos2(rect.left() + 12.0, rect.top() + 15.0), Align2::LEFT_CENTER, "💽", FontId::proportional(15.0), self.pal.text_dim);
                        ui.painter().text(pos2(rect.left() + 36.0, rect.top() + 14.0), Align2::LEFT_CENTER, &p.label, FontId::proportional(13.5), self.pal.header_text);
                        let sub = if busy { "montando…".to_string() } else { format!("{} · {} · clic para montar", p.device.trim_start_matches("/dev/"), p.fstype) };
                        ui.painter().text(pos2(rect.left() + 36.0, rect.top() + 31.0), Align2::LEFT_CENTER, sub, FontId::proportional(10.5), self.pal.text_dim);
                        let resp = resp.on_hover_text(format!("{} ({}) — sin montar", p.device, fmt_size(p.size)));
                        if resp.clicked() && !busy {
                            actions.push(Action::MountPartition(p.device.clone(), p.label.clone()));
                        }
                    }
                    // Etiquetas de colores
                    let counts = self.tags.counts();
                    if counts.iter().any(|&c| c > 0) {
                        ui.add_space(8.0);
                        section(ui, "🏷 Etiquetas", self.pal.text_dim);
                        for (t, &n) in counts.iter().enumerate() {
                            if n == 0 {
                                continue;
                            }
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, Rounding::same(5.0), self.pal.hover);
                            }
                            ui.painter().circle_filled(pos2(rect.left() + 18.0, rect.center().y), 6.0, tags::color(t as u8));
                            ui.painter().text(pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, format!("{}  ({n})", tags::name(t as u8)), FontId::proportional(13.5), self.pal.header_text);
                            if resp.clicked() {
                                actions.push(Action::ShowTag(t as u8));
                            }
                        }
                    }
                });
            });
    }

    pub(super) fn place(
        &mut self,
        ui: &mut egui::Ui,
        icon: &str,
        label: &str,
        path: &Path,
        current: &Path,
        space: Option<(u64, u64)>,
    ) -> egui::Response {
        let h = if space.is_some() { 44.0 } else { 30.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let active = current == path;
        let dragging = self.drag.is_some();
        let is_target = dragging
            && resp.contains_pointer()
            && !path.starts_with("/proc")
            && !path.to_string_lossy().starts_with("shell:");
        if is_target {
            self.drop_target = Some(path.to_path_buf());
        }
        let p = &self.pal;
        let bg = if is_target || active {
            Some(p.selected)
        } else if resp.hovered() {
            Some(p.hover)
        } else {
            None
        };
        if let Some(bg) = bg {
            ui.painter().rect_filled(rect, Rounding::same(5.0), bg);
        }
        if active {
            let bar = egui::Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, 14.0));
            ui.painter().rect_filled(bar, Rounding::same(2.0), p.accent);
        }
        if is_target {
            ui.painter()
                .rect_stroke(rect, Rounding::same(5.0), Stroke::new(1.5_f32, p.accent));
        }
        let top = rect.top() + 15.0;
        ui.painter().text(
            pos2(rect.left() + 12.0, top),
            Align2::LEFT_CENTER,
            icon,
            FontId::proportional(15.0),
            p.accent,
        );
        let galley = ui.painter().layout(
            label.to_string(),
            FontId::proportional(13.5),
            p.header_text,
            rect.width() - 44.0,
        );
        ui.painter().galley(
            pos2(rect.left() + 36.0, top - galley.size().y / 2.0),
            galley,
            p.header_text,
        );
        if let Some((free, total)) = space {
            let used = if total > 0 {
                1.0 - free as f32 / total as f32
            } else {
                0.0
            };
            let bar = egui::Rect::from_min_size(
                pos2(rect.left() + 36.0, rect.top() + 27.0),
                vec2(rect.width() - 46.0, 5.0),
            );
            ui.painter().rect_filled(bar, Rounding::same(2.0), p.border);
            let mut fillr = bar;
            fillr.set_width(bar.width() * used);
            let color = if used > 0.9 {
                Color32::from_rgb(0xd1, 0x34, 0x38)
            } else {
                p.accent
            };
            ui.painter().rect_filled(fillr, Rounding::same(2.0), color);
            ui.painter().text(
                pos2(rect.left() + 36.0, rect.top() + 39.0),
                Align2::LEFT_CENTER,
                format!("{} libres de {}", fmt_size(free), fmt_size(total)),
                FontId::proportional(10.5),
                p.text_dim,
            );
        }
        resp.on_hover_text(path.display().to_string())
    }
}

impl ExploraApp {
    pub(super) fn account_row(
        &mut self,
        ui: &mut egui::Ui,
        acc: &Account,
        current: &Path,
        k: usize,
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
        let resp = resp.on_hover_text(match &acc.path {
            Some(p) => p.display().to_string(),
            None => "Clic para conectar".to_string(),
        });
        let active = acc
            .path
            .as_ref()
            .map(|p| current.starts_with(p))
            .unwrap_or(false);
        let is_target = self.drag.is_some() && resp.contains_pointer() && acc.path.is_some();
        if is_target {
            self.drop_target = acc.path.clone();
        }
        let p = &self.pal;
        if active || is_target {
            ui.painter()
                .rect_filled(rect, Rounding::same(5.0), p.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, Rounding::same(5.0), p.hover);
        }
        if active {
            let bar = egui::Rect::from_min_size(rect.left_top() + vec2(0.0, 10.0), vec2(3.0, 22.0));
            ui.painter().rect_filled(bar, Rounding::same(2.0), p.accent);
        }
        ui.painter().text(
            pos2(rect.left() + 12.0, rect.top() + 15.0),
            Align2::LEFT_CENTER,
            "☁",
            FontId::proportional(16.0),
            acc.provider.color(),
        );
        ui.painter().text(
            pos2(rect.left() + 36.0, rect.top() + 14.0),
            Align2::LEFT_CENTER,
            acc.title(),
            FontId::proportional(13.5),
            p.header_text,
        );
        let connecting = self.connecting.as_deref() == Some(acc.identity.as_str());
        let state = if connecting {
            "conectando…"
        } else if acc.path.is_some() {
            "conectado"
        } else if acc.uri.is_some() {
            "clic para conectar"
        } else {
            "no disponible"
        };
        let mut sub = format!("{} · {state}", acc.identity);
        if sub.chars().count() > 34 {
            sub = sub.chars().take(33).collect::<String>() + "…";
        }
        ui.painter().text(
            pos2(rect.left() + 36.0, rect.top() + 31.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(10.5),
            p.text_dim,
        );
        let _ = k;
        resp
    }

    pub(super) fn start_mount(&mut self, pane: usize, acc: Account) {
        if self.connecting.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.connecting = Some(acc.identity.clone());
        self.toast(format!("Conectando con {}…", acc.provider.label()), false);
        let title = acc.provider.label().to_string();
        std::thread::spawn(move || {
            let r = online::mount(&acc);
            let _ = tx.send((pane, title, r));
        });
        self.mount_rx = Some(rx);
    }

    pub(super) fn poll_mount(&mut self) {
        let Some(rx) = &self.mount_rx else { return };
        if let Ok((pane, title, r)) = rx.try_recv() {
            self.mount_rx = None;
            self.connecting = None;
            match r {
                Ok(path) => {
                    self.toast(format!("✔ {title} listo"), false);
                    *self.accounts_state.lock().unwrap() = online::scan();
                    self.tabs[self.active_tab].panes[pane].navigate(path);
                }
                Err(e) => self.toast(e, true),
            }
        }
    }
}

pub(super) fn section(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).size(12.0).color(color).strong());
    ui.add_space(2.0);
}

pub(super) fn place_icon(p: &Path) -> &'static str {
    if Some(p.to_path_buf()) == dirs::desktop_dir() {
        "🖥"
    } else if Some(p.to_path_buf()) == dirs::download_dir() {
        "⬇"
    } else if Some(p.to_path_buf()) == dirs::document_dir() {
        "📄"
    } else if Some(p.to_path_buf()) == dirs::picture_dir() {
        "🖼"
    } else if Some(p.to_path_buf()) == dirs::audio_dir() {
        "🎵"
    } else if Some(p.to_path_buf()) == dirs::video_dir() {
        "🎬"
    } else {
        "📁"
    }
}
