//! Pestañas, barra de herramientas, barra de estado y terminal integrada.

use super::*;
use crate::config::ThemePref;
use crate::ops::TransferMode;
use crate::pane::{Row, ViewMode};
use crate::term::Terminal;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Layout, RichText, Rounding, Sense, Stroke, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

// ================================================================ pestañas y barra de comandos

impl ExploraApp {
    pub(super) fn ui_tabs(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let pal = self.pal.clone();
        egui::TopBottomPanel::top("tabs")
            .frame(
                egui::Frame::none()
                    .fill(pal.sidebar)
                    .inner_margin(egui::Margin {
                        left: 8.0,
                        right: 8.0,
                        top: 6.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut close = None;
                    let mut activate = None;
                    for (i, t) in self.tabs.iter().enumerate() {
                        let p = &t.panes[if self.cfg.dual { t.active } else { 0 }];
                        let mut title = p.title();
                        if title.chars().count() > 22 {
                            title = title.chars().take(21).collect::<String>() + "…";
                        }
                        let active = i == self.active_tab;
                        let icon = if p.is_trash() {
                            "🗑"
                        } else if p.searching_mode {
                            "🔍"
                        } else {
                            "📁"
                        };
                        let size = vec2(190.0, 32.0);
                        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                        let bg = if active {
                            pal.content
                        } else if resp.hovered() {
                            pal.hover
                        } else {
                            pal.sidebar
                        };
                        ui.painter().rect_filled(
                            rect,
                            Rounding {
                                nw: 8.0,
                                ne: 8.0,
                                sw: 0.0,
                                se: 0.0,
                            },
                            bg,
                        );
                        ui.painter().text(
                            rect.left_center() + vec2(10.0, 0.0),
                            Align2::LEFT_CENTER,
                            format!("{icon}  {title}"),
                            FontId::proportional(13.5),
                            pal.header_text,
                        );
                        let xr = egui::Rect::from_center_size(
                            rect.right_center() - vec2(16.0, 0.0),
                            vec2(20.0, 20.0),
                        );
                        let xresp = ui.interact(xr, Id::new(("tabx", i)), Sense::click());
                        if self.tabs.len() > 1 && (resp.hovered() || active || xresp.hovered()) {
                            if xresp.hovered() {
                                ui.painter().rect_filled(xr, Rounding::same(4.0), pal.hover);
                            }
                            ui.painter().text(
                                xr.center(),
                                Align2::CENTER_CENTER,
                                "🗙",
                                FontId::proportional(12.0),
                                pal.text_dim,
                            );
                        }
                        if xresp.clicked() || resp.middle_clicked() {
                            close = Some(i);
                        } else if resp.clicked() {
                            activate = Some(i);
                        }
                        let path = p.path.clone();
                        resp.on_hover_text(path.display().to_string())
                            .context_menu(|ui| {
                                if ui.button("Duplicar pestaña").clicked() {
                                    actions.push(Action::NewTab(path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Cerrar pestaña").clicked() {
                                    close = Some(i);
                                    ui.close_menu();
                                }
                            });
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("+").size(18.0)).frame(false))
                        .on_hover_text("Nueva pestaña (Ctrl+T)")
                        .clicked()
                    {
                        let p = dirs::home_dir().unwrap_or("/".into());
                        actions.push(Action::NewTab(p));
                    }
                    if let Some(i) = activate {
                        self.active_tab = i;
                    }
                    if let Some(i) = close {
                        self.close_tab(i);
                    }
                });
            });
    }

    pub(super) fn ui_toolbar(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let fill = self.pal.content;
        let border = self.pal.border;
        let ai = self.active_index();
        let accent = self.pal.accent;
        let undo_label = self.undo.last().map(|u| u.label.clone());
        let is_root_mode = self.is_root;
        egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::none()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .stroke(Stroke::new(1.0_f32, border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // En ventanas angostas los menús muestran solo el icono
                    let compact = ui.available_width() < 1050.0;
                    let semi = ui.available_width() < 1340.0;
                    let here = self.pane().path.clone();
                    let sel = self.pane().selected_paths();
                    let has_sel = !sel.is_empty();
                    let is_trash = self.pane().is_trash();
                    let searching = self.pane().searching_mode;

                    ui.menu_button(if semi { "➕ ⏷" } else { "➕ Nuevo  ⏷" }, |ui| {
                        if ui.button("📁  Carpeta").clicked() {
                            actions.push(Action::NewFolder(here.clone()));
                            ui.close_menu();
                        }
                        if ui.button("📄  Documento de texto").clicked() {
                            actions.push(Action::NewFile(here.clone()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("📑  Pestaña nueva").clicked() {
                            actions.push(Action::NewTab(here.clone()));
                            ui.close_menu();
                        }
                    });
                    ui.separator();
                    if tool(ui, "✂", "Cortar (Ctrl+X)", has_sel) {
                        actions.push(Action::Cut(sel.clone()));
                    }
                    if tool(ui, "🗐", "Copiar (Ctrl+C)", has_sel) {
                        actions.push(Action::Copy(sel.clone()));
                    }
                    if tool(
                        ui,
                        "📋",
                        "Pegar (Ctrl+V)",
                        self.clip.is_some() && !searching,
                    ) {
                        actions.push(Action::Paste(here.clone()));
                    }
                    if tool(ui, "✏", "Cambiar nombre (F2)", has_sel) {
                        if sel.len() == 1 {
                            actions.push(Action::Rename(sel[0].clone()));
                        } else {
                            actions.push(Action::Bulk(sel.clone()));
                        }
                    }
                    if tool(
                        ui,
                        "🗑",
                        if is_trash {
                            "Eliminar permanentemente"
                        } else {
                            "Enviar a la papelera (Supr)"
                        },
                        has_sel,
                    ) {
                        if is_trash {
                            actions.push(Action::Delete(sel.clone()));
                        } else {
                            actions.push(Action::Trash(sel.clone()));
                        }
                    }
                    let undo_tip = match &undo_label {
                        Some(l) => format!("Deshacer: {l} (Ctrl+Z)"),
                        None => "Nada que deshacer".to_string(),
                    };
                    if tool(ui, "⟲", &undo_tip, undo_label.is_some()) {
                        actions.push(Action::Undo);
                    }
                    ui.separator();

                    // ----- Ordenar
                    let p = self.pane();
                    ui.menu_button(
                        if compact {
                            "↕ ⏷"
                        } else {
                            "↕ Ordenar  ⏷"
                        },
                        |ui| {
                            for k in [
                                SortKey::Nombre,
                                SortKey::Extension,
                                SortKey::Tipo,
                                SortKey::Tamano,
                                SortKey::Modificado,
                                SortKey::Creado,
                                SortKey::Ubicacion,
                            ] {
                                if k == SortKey::Ubicacion && !p.searching_mode {
                                    continue;
                                }
                                if ui.radio(p.sort == k, k.label()).clicked() {
                                    p.sort = k;
                                    p.dirty = true;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui.radio(p.asc, "Ascendente").clicked() {
                                p.asc = true;
                                p.dirty = true;
                            }
                            if ui.radio(!p.asc, "Descendente").clicked() {
                                p.asc = false;
                                p.dirty = true;
                            }
                        },
                    );
                    ui.menu_button(
                        if compact {
                            "📚 ⏷"
                        } else {
                            "📚 Agrupar  ⏷"
                        },
                        |ui| {
                            for g in [
                                GroupBy::Ninguno,
                                GroupBy::Tipo,
                                GroupBy::Extension,
                                GroupBy::Fecha,
                                GroupBy::Tamano,
                                GroupBy::Letra,
                                GroupBy::Ubicacion,
                            ] {
                                if g == GroupBy::Ubicacion && !p.searching_mode {
                                    continue;
                                }
                                if ui.radio(p.group == g, g.label()).clicked() {
                                    p.group = g;
                                    p.collapsed.clear();
                                    p.dirty = true;
                                    ui.close_menu();
                                }
                            }
                            if p.group != GroupBy::Ninguno {
                                ui.separator();
                                if ui.button("Contraer todos los grupos").clicked() {
                                    for r in &p.rows {
                                        if let Row::Header { key, .. } = r {
                                            p.collapsed.insert(key.clone());
                                        }
                                    }
                                    p.dirty = true;
                                    ui.close_menu();
                                }
                                if ui.button("Expandir todos los grupos").clicked() {
                                    p.collapsed.clear();
                                    p.dirty = true;
                                    ui.close_menu();
                                }
                            }
                        },
                    );

                    // ----- Filtrar
                    let filtering = p.cat_filter.is_some() || p.ext_filter.is_some();
                    let fl = if compact {
                        "⛃ ⏷"
                    } else {
                        "⛃ Filtrar  ⏷"
                    };
                    let ftxt = if filtering {
                        RichText::new(fl).color(accent).strong()
                    } else {
                        RichText::new(fl)
                    };
                    let cats = p.categories_present();
                    let exts = p.extensions_present();
                    ui.menu_button(ftxt, |ui| {
                        if ui.button("✖  Quitar filtros").clicked() {
                            p.cat_filter = None;
                            p.ext_filter = None;
                            p.dirty = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.label(RichText::new("Por tipo").small().weak());
                        for (c, n) in &cats {
                            if ui
                                .radio(
                                    p.cat_filter == Some(*c),
                                    format!("{}  {}  ({n})", c.icon(), c.label()),
                                )
                                .clicked()
                            {
                                p.cat_filter = if p.cat_filter == Some(*c) {
                                    None
                                } else {
                                    Some(*c)
                                };
                                p.dirty = true;
                                ui.close_menu();
                            }
                        }
                        if !exts.is_empty() {
                            ui.separator();
                            ui.label(RichText::new("Por extensión").small().weak());
                            egui::ScrollArea::vertical()
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    for (e, n) in &exts {
                                        if ui
                                            .radio(
                                                p.ext_filter.as_deref() == Some(e.as_str()),
                                                format!(".{e}  ({n})"),
                                            )
                                            .clicked()
                                        {
                                            p.ext_filter =
                                                if p.ext_filter.as_deref() == Some(e.as_str()) {
                                                    None
                                                } else {
                                                    Some(e.clone())
                                                };
                                            p.dirty = true;
                                            ui.close_menu();
                                        }
                                    }
                                });
                        }
                    });

                    // ----- Ver
                    let mut cfg_changed = false;
                    let cfg = &mut self.cfg;
                    let p = &mut self.tabs[self.active_tab].panes[ai];
                    ui.menu_button(if compact { "👁 ⏷" } else { "👁 Ver  ⏷" }, |ui| {
                        ui.label(RichText::new("Diseño").small().weak());
                        if ui
                            .radio(p.view == ViewMode::Detalles, "☰  Detalles   (Ctrl+1)")
                            .clicked()
                        {
                            p.view = ViewMode::Detalles;
                        }
                        if ui
                            .radio(p.view == ViewMode::Iconos, "⊞  Iconos   (Ctrl+2)")
                            .clicked()
                        {
                            p.view = ViewMode::Iconos;
                        }
                        if p.view == ViewMode::Iconos {
                            ui.horizontal(|ui| {
                                ui.label("Tamaño");
                                cfg_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut cfg.icon_size, 48.0..=256.0)
                                            .show_value(false),
                                    )
                                    .changed();
                            });
                        }
                        ui.separator();
                        ui.label(RichText::new("Mostrar").small().weak());
                        cfg_changed |= ui
                            .checkbox(&mut cfg.checkboxes, "Casillas de elementos")
                            .changed();
                        cfg_changed |= ui
                            .checkbox(&mut cfg.show_ext_in_name, "Extensiones en el nombre")
                            .changed();
                        if ui
                            .checkbox(&mut cfg.show_hidden, "Archivos ocultos   (Ctrl+H)")
                            .changed()
                        {
                            cfg_changed = true;
                        }
                        if ui
                            .checkbox(&mut cfg.folders_first, "Carpetas primero")
                            .changed()
                        {
                            cfg_changed = true;
                            p.dirty = true;
                        }
                        cfg_changed |= ui
                            .checkbox(&mut cfg.show_preview, "Panel de vista previa")
                            .changed();
                        cfg_changed |= ui.checkbox(&mut cfg.dual, "Panel doble   (F3)").changed();
                        ui.separator();
                        ui.label(RichText::new("Tema").small().weak());
                        for (t, l) in [
                            (ThemePref::Sistema, "Igual que el sistema"),
                            (ThemePref::Claro, "Claro"),
                            (ThemePref::Oscuro, "Oscuro"),
                        ] {
                            if ui.radio(cfg.theme == t, l).clicked() {
                                cfg.theme = t;
                                cfg_changed = true;
                            }
                        }
                    });
                    if cfg_changed {
                        self.cfg_dirty = true;
                        for t in &mut self.tabs {
                            for p in &mut t.panes {
                                p.dirty = true;
                            }
                        }
                    }

                    // ----- Seleccionar
                    let p = self.pane();
                    ui.menu_button(
                        if semi {
                            "☑ ⏷"
                        } else {
                            "☑ Seleccionar  ⏷"
                        },
                        |ui| {
                            if ui.button("Seleccionar todo   (Ctrl+A)").clicked() {
                                p.select_all();
                                ui.close_menu();
                            }
                            if ui.button("No seleccionar nada   (Esc)").clicked() {
                                p.selected.clear();
                                ui.close_menu();
                            }
                            if ui.button("Invertir selección   (Ctrl+I)").clicked() {
                                p.invert_selection();
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.label(RichText::new("Seleccionar por tipo").small().weak());
                            for (c, n) in p.categories_present() {
                                if ui
                                    .button(format!("{}  {}  ({n})", c.icon(), c.label()))
                                    .clicked()
                                {
                                    let v: Vec<PathBuf> = p
                                        .order
                                        .iter()
                                        .map(|&i| &p.source()[i])
                                        .filter(|e| e.category == c)
                                        .map(|e| e.path.clone())
                                        .collect();
                                    p.select_paths(&v);
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                    ui.menu_button(
                        if semi {
                            "🛠 ⏷"
                        } else {
                            "🛠 Herramientas  ⏷"
                        },
                        |ui| {
                            if ui.button("📊  Analizar espacio de esta carpeta").clicked() {
                                actions.push(Action::AnalyzeSpace(here.clone()));
                                ui.close_menu();
                            }
                            if ui.button("📊  Analizar todo el disco (/)").clicked() {
                                actions.push(Action::AnalyzeSpace(crate::sys::system_root()));
                                ui.close_menu();
                            }
                            if ui.button("🗐  Buscar duplicados aquí").clicked() {
                                actions.push(Action::FindDuplicates(here.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("🖧  Conectar a servidor…").clicked() {
                                actions.push(Action::ConnectServer(String::new()));
                                ui.close_menu();
                            }
                            if ui
                                .button("🛡  Abrir esta carpeta como administrador")
                                .clicked()
                            {
                                actions.push(Action::AdminOpen(here.clone()));
                                ui.close_menu();
                            }
                        },
                    );
                    ui.separator();
                    if is_root_mode {
                        ui.label(
                            RichText::new(if semi {
                                " 🛡 "
                            } else {
                                " 🛡 ADMINISTRADOR "
                            })
                            .color(Color32::WHITE)
                            .background_color(Color32::from_rgb(0xc4, 0x2b, 0x1c))
                            .strong(),
                        );
                    }
                    if tool(ui, "🖥", "Abrir terminal aquí (F4)", true) {
                        actions.push(Action::Terminal(here.clone()));
                    }
                    if is_trash {
                        if ui
                            .button("🗑 Vaciar")
                            .on_hover_text("Vaciar papelera")
                            .clicked()
                        {
                            actions.push(Action::EmptyTrash);
                        }
                        if ui
                            .add_enabled(has_sel, egui::Button::new("♻ Restaurar"))
                            .clicked()
                        {
                            actions.push(Action::Restore(sel.clone()));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button(RichText::new("☰").size(16.0), |ui| {
                            if ui
                                .add_enabled(
                                    sel.len() > 1,
                                    egui::Button::new("✏  Renombrado masivo…"),
                                )
                                .clicked()
                            {
                                actions.push(Action::Bulk(sel.clone()));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has_sel, egui::Button::new("📦  Comprimir en .zip…"))
                                .clicked()
                            {
                                actions.push(Action::Compress(sel.clone(), true));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has_sel, egui::Button::new("🔗  Copiar ruta"))
                                .clicked()
                            {
                                actions.push(Action::CopyPath(sel.clone()));
                                ui.close_menu();
                            }
                            if ui.button("ℹ  Propiedades   (Alt+Enter)").clicked() {
                                actions.push(Action::Props(if has_sel {
                                    sel.clone()
                                } else {
                                    vec![here.clone()]
                                }));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("🖧  Conectar a servidor…").clicked() {
                                actions.push(Action::ConnectServer(String::new()));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has_sel, egui::Button::new("🔀  Abrir con…"))
                                .clicked()
                            {
                                actions.push(Action::OpenWith(sel.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("⚙  Opciones").clicked() {
                                self.dialog = Some(Dialog::Settings);
                                ui.close_menu();
                            }
                            if ui.button("⌨  Atajos de teclado").clicked() {
                                self.dialog = Some(Dialog::Shortcuts);
                                ui.close_menu();
                            }
                            if ui.button("ℹ  Acerca del Explorador de archivos").clicked() {
                                self.dialog = Some(Dialog::About);
                                ui.close_menu();
                            }
                        });
                        let dual_txt = if self.cfg.dual {
                            RichText::new("⊞").size(17.0).color(self.pal.accent)
                        } else {
                            RichText::new("⊞").size(17.0)
                        };
                        if ui
                            .add(
                                egui::Button::new(dual_txt)
                                    .frame(false)
                                    .min_size(vec2(32.0, 28.0)),
                            )
                            .on_hover_text("Panel doble (F3)")
                            .clicked()
                        {
                            self.cfg.dual = !self.cfg.dual;
                            self.cfg_dirty = true;
                        }
                        let prev_txt = if self.cfg.show_preview {
                            RichText::new("📰").size(17.0).color(self.pal.accent)
                        } else {
                            RichText::new("📰").size(17.0)
                        };
                        if ui
                            .add(
                                egui::Button::new(prev_txt)
                                    .frame(false)
                                    .min_size(vec2(32.0, 28.0)),
                            )
                            .on_hover_text("Panel de vista previa")
                            .clicked()
                        {
                            self.cfg.show_preview = !self.cfg.show_preview;
                            self.cfg_dirty = true;
                        }
                    });
                });
            });
    }

    pub(super) fn ui_status(&mut self, ctx: &egui::Context, _actions: &mut Vec<Action>) {
        let mut toggle_term = false;
        let fill = self.pal.sidebar;
        let path = self.pane().path.clone();
        let space = self.free_space(&path);
        let dim = self.pal.text_dim;
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::none()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let p = &self.tabs[self.active_tab].panes[if self.cfg.dual {
                        self.tabs[self.active_tab].active
                    } else {
                        0
                    }];
                    let tt = if self.term_open {
                        RichText::new("⌨ Terminal").color(self.pal.accent)
                    } else {
                        RichText::new("⌨ Terminal")
                    };
                    if ui
                        .add(egui::Button::new(tt).frame(false))
                        .on_hover_text("Terminal integrada (F12)")
                        .clicked()
                    {
                        toggle_term = true;
                    }
                    ui.separator();
                    ui.label(format!("{} elementos", p.order.len()));
                    if !p.selected.is_empty() {
                        let size: u64 = p.selected_entries().iter().map(|e| e.size).sum();
                        let folders = p.selected_entries().iter().filter(|e| e.is_dir).count();
                        let extra = if size > 0 {
                            format!("  ({})", fmt_size(size))
                        } else {
                            String::new()
                        };
                        ui.separator();
                        let n = p.selected.len();
                        let sel = if n == 1 {
                            "1 seleccionado".to_string()
                        } else {
                            format!("{n} seleccionados")
                        };
                        let carpetas = match folders {
                            0 => String::new(),
                            1 => " · 1 carpeta".to_string(),
                            f => format!(" · {f} carpetas"),
                        };
                        ui.label(format!("{sel}{extra}{carpetas}"));
                    }
                    if p.sizes_running() && self.cfg.folder_sizes {
                        ui.separator();
                        ui.spinner();
                        ui.label(RichText::new("Calculando tamaño de carpetas…").color(dim));
                    }
                    if p.search_running() {
                        ui.separator();
                        ui.spinner();
                        ui.label(format!(
                            "Buscando en subcarpetas… {} resultados",
                            p.results.len()
                        ));
                    } else if p.searching_mode {
                        ui.separator();
                        ui.label(format!(
                            "Búsqueda terminada: {} resultados",
                            p.results.len()
                        ));
                    }
                    if let Some((v, m)) = &self.clip {
                        ui.separator();
                        let verb = if *m == TransferMode::Move {
                            "cortados"
                        } else {
                            "copiados"
                        };
                        ui.label(RichText::new(format!("📋 {} {verb}", v.len())).color(dim));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((free, total)) = space {
                            ui.label(
                                RichText::new(format!(
                                    "{} libres de {}",
                                    fmt_size(free),
                                    fmt_size(total)
                                ))
                                .color(dim),
                            );
                        }
                        let mut cancel_job = None;
                        for (i, j) in self.jobs.iter().enumerate().take(2) {
                            let g = j.progress.lock().unwrap();
                            let frac = if g.total > 0 {
                                g.done as f32 / g.total as f32
                            } else {
                                0.0
                            };
                            if ui.small_button("✖").on_hover_text("Cancelar").clicked() {
                                cancel_job = Some(i);
                            }
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(140.0)
                                    .show_percentage(),
                            );
                            ui.label(&j.title).on_hover_text(&g.current);
                            ui.separator();
                        }
                        if let Some(i) = cancel_job {
                            self.jobs[i].cancel.store(true, Ordering::Relaxed);
                        }
                    });
                });
            });
        if toggle_term {
            self.toggle_terminal(ctx);
        }
    }

    pub(super) fn toggle_terminal(&mut self, ctx: &egui::Context) {
        self.term_open = !self.term_open;
        if self.term_open {
            let need_new = self.term.as_ref().map(|t| t.exited).unwrap_or(true);
            if need_new {
                let dir = self.pane().path.clone();
                match Terminal::spawn(&dir, ctx.clone()) {
                    Ok(t) => self.term = Some(t),
                    Err(e) => {
                        self.toast(e, true);
                        self.term_open = false;
                    }
                }
            }
            if let Some(t) = &mut self.term {
                t.focused = true;
            }
        } else if let Some(t) = &mut self.term {
            t.focused = false;
        }
    }

    pub(super) fn ui_terminal(&mut self, ctx: &egui::Context) {
        if !self.term_open {
            self.term_rect = None;
            return;
        }
        // Clic fuera de la terminal le quita el foco
        if let (Some(r), Some(t)) = (self.term_rect, self.term.as_mut()) {
            let pressed_outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .map(|p| !r.contains(p))
                        .unwrap_or(false)
            });
            if pressed_outside {
                t.focused = false;
            }
        }
        let here = self.pane().path.clone();
        let pal = self.pal.clone();
        let mut close = false;
        let mut restart = false;
        let mut cd = false;
        egui::TopBottomPanel::bottom("terminal")
            .resizable(true)
            .default_height(260.0)
            .height_range(120.0..=700.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.sidebar)
                    .inner_margin(egui::Margin::symmetric(8.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let title = self
                        .term
                        .as_ref()
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    ui.label(RichText::new(format!("⌨ Terminal · {title}")).strong());
                    ui.label(
                        RichText::new(
                            "F12 para mostrar u ocultar · Mayús+RePág para ver el historial",
                        )
                        .small()
                        .color(pal.text_dim),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("✖")
                            .on_hover_text("Ocultar (la sesión sigue abierta)")
                            .clicked()
                        {
                            close = true;
                        }
                        if ui
                            .small_button("➕ Nueva")
                            .on_hover_text("Cerrar esta y abrir otra terminal")
                            .clicked()
                        {
                            restart = true;
                        }
                        if ui
                            .small_button("📍 Ir a la carpeta actual")
                            .on_hover_text(here.display().to_string())
                            .clicked()
                        {
                            cd = true;
                        }
                    });
                });
                ui.add_space(2.0);
                if let Some(t) = &mut self.term {
                    let r = t.ui(ui, pal.dark, pal.accent);
                    self.term_rect = Some(r.rect);
                }
            });
        if cd && let Some(t) = &mut self.term {
            t.cd(&here);
            t.focused = true;
        }
        if restart {
            if let Some(mut t) = self.term.take() {
                t.kill();
            }
            match Terminal::spawn(&here, ctx.clone()) {
                Ok(t) => self.term = Some(t),
                Err(e) => self.toast(e, true),
            }
        }
        if close {
            self.term_open = false;
            if let Some(t) = &mut self.term {
                t.focused = false;
            }
        }
    }
}

pub(super) fn tool(ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(icon).size(17.0))
            .frame(false)
            .min_size(vec2(32.0, 28.0)),
    )
    .on_hover_text(tip)
    .on_disabled_hover_text(tip)
    .clicked()
}
