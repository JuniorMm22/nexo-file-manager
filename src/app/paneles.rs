//! Paneles de archivos: barra de direcciones, vista de detalles, iconos y menús.

use super::*;
use crate::apps;
use crate::config::Config;
use crate::fsmodel::{self};
use crate::online::{self, Account};
use crate::ops::{self, TransferMode};
use crate::pane::{Pane, Row, ViewMode};
use crate::tags::{self, TagStore};
use crate::theme::{self, Palette};
use crate::thumbs::{self, Thumbs};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Key, Layout, RichText, Rounding, Sense, Stroke, pos2,
    vec2,
};
use egui_extras::{Column, TableBuilder};
use std::path::PathBuf;

// ================================================================ zona central (paneles)

pub(super) struct PaneCtx<'a> {
    cfg: &'a Config,
    pal: &'a Palette,
    thumbs: &'a mut Thumbs,
    dragging: bool,
    drop_target: &'a mut Option<PathBuf>,
    start_drag: &'a mut Option<Vec<PathBuf>>,
    clip: &'a Option<(Vec<PathBuf>, TransferMode)>,
    focus_search: bool,
    focus_address: bool,
    idx: usize,
    is_active: bool,
    accounts: &'a [Account],
    apps: &'a [apps::DesktopApp],
    tags: &'a TagStore,
}

impl ExploraApp {
    pub(super) fn ui_central(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let fill = self.pal.content;
        let mut start_drag: Option<Vec<PathBuf>> = None;
        let apps_snapshot = self.apps.lock().unwrap().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(fill))
            .show(ctx, |ui| {
                let dual = self.cfg.dual;
                let n = if dual { 2 } else { 1 };
                let tab = &mut self.tabs[self.active_tab];
                let active = if dual { tab.active } else { 0 };
                let full = ui.available_rect_before_wrap();
                let w = full.width() / n as f32;
                for (i, pane) in tab.panes.iter_mut().enumerate().take(n) {
                    let rect = egui::Rect::from_min_size(
                        full.min + vec2(w * i as f32, 0.0),
                        vec2(w, full.height()),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::top_down(Align::Min))
                            .id_salt(("pane", i)),
                    );
                    child.set_clip_rect(rect.intersect(ui.clip_rect()));
                    let mut pc = PaneCtx {
                        cfg: &self.cfg,
                        pal: &self.pal,
                        thumbs: &mut self.thumbs,
                        dragging: self.drag.is_some(),
                        drop_target: &mut self.drop_target,
                        start_drag: &mut start_drag,
                        clip: &self.clip,
                        focus_search: self.focus_search == Some(i),
                        focus_address: self.focus_address == Some(i),
                        idx: i,
                        is_active: dual && i == active,
                        accounts: &self.accounts,
                        apps: &apps_snapshot,
                        tags: &self.tags,
                    };
                    pane_ui(&mut child, pane, &mut pc, actions);
                    if dual && i == 0 {
                        ui.painter().vline(
                            rect.right(),
                            rect.y_range(),
                            Stroke::new(1.0_f32, self.pal.border),
                        );
                    }
                }
                ui.allocate_rect(full, Sense::hover());
            });
        self.focus_search = None;
        self.focus_address = None;
        if let Some(p) = start_drag {
            self.start_drag(p);
        }
    }
}

pub(super) fn pane_ui(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
) {
    let pal = pc.pal;
    let idx = pc.idx;
    // Clic en cualquier parte del panel lo vuelve el activo
    if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.pointer.any_pressed()) {
        actions.push(Action::Activate(idx));
    }
    if pc.is_active {
        let r = ui.max_rect().shrink(0.5);
        ui.painter().rect_stroke(
            r,
            Rounding::ZERO,
            Stroke::new(1.0_f32, theme::blend(pal.content, pal.accent, 0.35)),
        );
    }

    // ----------------------------------------------------- barra de dirección
    egui::Frame::none().inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 8.0, bottom: 6.0 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if nav(ui, "⬅", "Atrás (Alt+←)", !pane.back.is_empty()) {
                pane.go_back();
            }
            if nav(ui, "➡", "Adelante (Alt+→)", !pane.fwd.is_empty()) {
                pane.go_forward();
            }
            if nav(ui, "⬆", "Subir un nivel (Alt+↑)", pane.path.parent().is_some()) {
                pane.go_up();
            }
            if nav(ui, "🔄", "Actualizar (F5)", true) {
                pane.load();
            }
            ui.add_space(4.0);

            let search_w = (ui.available_width() * 0.32).clamp(140.0, 300.0);
            let addr_w = ui.available_width() - search_w - 8.0;
            let addr_rect = egui::Rect::from_min_size(ui.cursor().min, vec2(addr_w, 30.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(addr_rect), |ui| {
                address_bar(ui, pane, pc, actions, addr_w);
            });
            ui.add_space(6.0);

            // ----- búsqueda
            let hint = if pane.searching_mode { "Buscar…".to_string() } else { format!("Buscar en {}", pane.title()) };
            let te = egui::TextEdit::singleline(&mut pane.filter)
                .hint_text(format!("🔍 {hint}"))
                .desired_width(search_w - 30.0)
                .margin(vec2(8.0, 6.0));
            let r = ui.add(te);
            if pc.focus_search {
                r.request_focus();
            }
            if r.changed() {
                pane.dirty = true;
                if pane.filter.is_empty() {
                    pane.stop_search();
                }
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !pane.filter.is_empty() {
                pane.start_search(pc.cfg.show_hidden);
            }
            r.on_hover_text("Escribe para filtrar esta carpeta.\nEnter = buscar también en subcarpetas.\nAdmite comodines: *.pdf  foto??.jpg");
            if pane.searching_mode || !pane.filter.is_empty() {
                if ui.add(egui::Button::new("✖").frame(false)).on_hover_text("Limpiar búsqueda (Esc)").clicked() {
                    pane.filter.clear();
                    pane.stop_search();
                    pane.dirty = true;
                }
            } else if ui
                .add(egui::Button::new("🔎").frame(false))
                .on_hover_text("Buscar en subcarpetas (Enter)")
                .clicked()
            {
                pc.focus_search = true;
            }
        });

        // Chips de filtros activos
        if pane.cat_filter.is_some() || pane.ext_filter.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Filtros:").small().color(pal.text_dim));
                if let Some(c) = pane.cat_filter
                    && ui.small_button(format!("{} {}  ✖", c.icon(), c.label())).clicked() {
                        pane.cat_filter = None;
                        pane.dirty = true;
                    }
                if let Some(e) = pane.ext_filter.clone()
                    && ui.small_button(format!(".{e}  ✖")).clicked() {
                        pane.ext_filter = None;
                        pane.dirty = true;
                    }
            });
        }
    });

    // ----------------------------------------------------- contenido
    let content_rect = ui.available_rect_before_wrap();
    let bg = ui.interact(content_rect, ui.id().with("bg"), Sense::click_and_drag());
    let mut item_rects: Vec<(PathBuf, egui::Rect)> = Vec::new();
    if pc.dragging && bg.contains_pointer() && !pane.searching_mode {
        *pc.drop_target = Some(pane.path.clone());
    }

    if pane.loading.is_some() && pane.entries.is_empty() {
        ui.add_space(50.0);
        ui.vertical_centered(|ui| {
            ui.spinner();
            ui.label(RichText::new("Cargando desde la nube…").color(pal.text_dim));
        });
    } else if let Some(err) = &pane.error {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("⚠")
                    .size(48.0)
                    .color(Color32::from_rgb(0xd1, 0x34, 0x38)),
            );
            ui.label(RichText::new(err).size(15.0));
        });
    } else if pane.order.is_empty() && pane.rows.is_empty() {
        ui.add_space(50.0);
        ui.vertical_centered(|ui| {
            let msg = if pane.search_running() {
                "Buscando…"
            } else if pane.searching_mode
                || !pane.filter.is_empty()
                || pane.cat_filter.is_some()
                || pane.ext_filter.is_some()
            {
                "Ningún elemento coincide con la búsqueda o los filtros."
            } else {
                "Esta carpeta está vacía."
            };
            ui.label(RichText::new(msg).color(pal.text_dim).size(15.0));
        });
    } else {
        match pane.view {
            ViewMode::Detalles => item_rects = details_view(ui, pane, pc, actions),
            ViewMode::Iconos => item_rects = icons_view(ui, pane, pc, actions),
        }
    }

    // ----- Selección con rectángulo (arrastrando desde un espacio vacío)
    if bg.drag_started()
        && !pc.dragging
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        let ctrl = ui.input(|i| i.modifiers.command);
        pane.band = Some((
            origin,
            if ctrl {
                pane.selected.clone()
            } else {
                Default::default()
            },
        ));
    }
    if let Some((origin, base)) = pane.band.clone() {
        if let Some(now) = ui.input(|i| i.pointer.hover_pos()) {
            let band = egui::Rect::from_two_pos(origin, now).intersect(content_rect);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                ui.id().with("band"),
            ));
            painter.rect(
                band,
                Rounding::same(2.0),
                pal.accent.gamma_multiply(0.18),
                Stroke::new(1.0_f32, pal.accent),
            );
            let mut sel = base.clone();
            for (p, r) in &item_rects {
                if r.intersects(band) {
                    sel.insert(p.clone());
                }
            }
            pane.selected = sel;
        }
        if bg.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            pane.band = None;
        }
    }

    let clicked_bg = bg.clicked();
    let pressed_bg = bg.secondary_clicked();
    if clicked_bg && !ui.input(|i| i.modifiers.command || i.modifiers.shift) {
        pane.selected.clear();
    }
    if pressed_bg {
        pane.selected.clear();
    }
    bg.context_menu(|ui| background_menu(ui, pane, pc, actions));
}

pub(super) fn nav(ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(icon).size(15.0))
            .frame(false)
            .min_size(vec2(30.0, 30.0)),
    )
    .on_hover_text(tip)
    .clicked()
}

pub(super) fn address_bar(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
    width: f32,
) {
    let pal = pc.pal;
    let idx = pc.idx;
    if pc.focus_address && !pane.editing_address {
        pane.editing_address = true;
        pane.address_text = pane.path.display().to_string();
    }
    if pane.editing_address {
        let id = ui.id().with("addr_edit");
        let r = ui.add(
            egui::TextEdit::singleline(&mut pane.address_text)
                .id(id)
                .desired_width(width)
                .margin(vec2(8.0, 6.0)),
        );
        if !r.has_focus() && !r.lost_focus() {
            r.request_focus();
        }
        if r.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                let mut t = pane.address_text.trim().to_string();
                if t.starts_with('~')
                    && let Some(h) = dirs::home_dir()
                {
                    t = t.replacen('~', &h.display().to_string(), 1);
                }
                if let Some(rest) = t.strip_prefix("file://") {
                    t = ops::percent_decode(rest);
                }
                let p = PathBuf::from(&t);
                if t.contains("://") {
                    actions.push(Action::ConnectServer(t.clone()));
                } else if p.is_dir() {
                    actions.push(Action::Navigate(idx, p));
                } else if p.is_file()
                    && let Some(parent) = p.parent()
                {
                    actions.push(Action::Navigate(idx, parent.to_path_buf()));
                    pane.select_only_path(&p);
                }
            }
            pane.editing_address = false;
        }
        return;
    }

    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    ui.painter().rect(
        rect,
        Rounding::same(5.0),
        ui.visuals().extreme_bg_color,
        Stroke::new(1.0_f32, pal.border),
    );
    if resp.clicked() {
        pane.editing_address = true;
        pane.address_text = pane.path.display().to_string();
    }
    resp.on_hover_text("Clic para escribir una ruta (Ctrl+L)");

    // Migas de pan: 🏠 › Documentos › Proyectos
    let home = dirs::home_dir();
    let mut crumbs: Vec<(String, PathBuf)> = Vec::new();
    let mut acc = PathBuf::new();
    let mut comps: Vec<std::path::Component> = pane.path.components().collect();
    if let Some((label, root)) = online::friendly_root(&pane.path, pc.accounts) {
        // ☁ Google Drive › Carpeta › Subcarpeta (con los nombres reales)
        let skip = root.components().count();
        crumbs.push((label, root.clone()));
        acc = root;
        comps = comps.split_off(skip.min(comps.len()));
        for comp in comps.drain(..) {
            acc.push(comp);
            let l = online::cached_name(&acc)
                .unwrap_or_else(|| comp.as_os_str().to_string_lossy().to_string());
            crumbs.push((l, acc.clone()));
        }
    }
    let mut drive: Option<String> = None;
    for comp in comps {
        acc.push(comp);
        let label = match comp {
            // En Windows la ruta empieza con «C:» y luego «\\»: se muestran juntas como «C:»
            std::path::Component::Prefix(p) => {
                drive = Some(p.as_os_str().to_string_lossy().to_string());
                continue;
            }
            std::path::Component::RootDir => match drive.take() {
                Some(d) => format!("💽 {d}"),
                None => "💻".to_string(),
            },
            c => c.as_os_str().to_string_lossy().to_string(),
        };
        if Some(&acc) == home.as_ref() {
            crumbs.clear();
            crumbs.push(("🏠 Personal".into(), acc.clone()));
            continue;
        }
        crumbs.push((label, acc.clone()));
    }
    if pane.searching_mode {
        crumbs.push((
            format!(
                "🔍 «{}»",
                pane.search
                    .as_ref()
                    .map(|s| s.query.clone())
                    .unwrap_or_default()
            ),
            pane.path.clone(),
        ));
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(6.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    inner.set_clip_rect(rect.shrink(2.0));
    inner.spacing_mut().item_spacing.x = 0.0;
    // Si no cabe, mostramos solo los últimos
    let font = FontId::proportional(13.5);
    let mut total = 0.0;
    let mut first_shown = crumbs.len();
    for (i, (l, _)) in crumbs.iter().enumerate().rev() {
        let w = inner.fonts(|f| {
            f.layout_no_wrap(l.clone(), font.clone(), Color32::WHITE)
                .size()
                .x
        }) + 30.0;
        if total + w > width - 40.0 && i + 1 < crumbs.len() {
            break;
        }
        total += w;
        first_shown = i;
    }
    if first_shown > 0 {
        let hidden: Vec<(String, PathBuf)> = crumbs[..first_shown].to_vec();
        inner.menu_button("«", |ui| {
            for (l, p) in hidden.iter().rev() {
                if ui.button(l).clicked() {
                    actions.push(Action::Navigate(idx, p.clone()));
                    ui.close_menu();
                }
            }
        });
    }
    let n = crumbs.len();
    for (i, (l, p)) in crumbs.into_iter().enumerate().skip(first_shown) {
        let r = inner.add(egui::Button::new(RichText::new(&l).font(font.clone())).frame(false));
        if r.clicked() {
            actions.push(Action::Navigate(idx, p.clone()));
        }
        if r.middle_clicked() {
            actions.push(Action::NewTab(p.clone()));
        }
        if pc.dragging && r.contains_pointer() {
            *pc.drop_target = Some(p.clone());
        }
        if i + 1 < n {
            inner.label(RichText::new(" › ").color(pal.text_dim));
        }
    }
}

pub(super) fn display_name(e: &Entry, cfg: &Config) -> String {
    if cfg.show_ext_in_name || e.is_dir || e.ext.is_empty() {
        e.name.clone()
    } else {
        e.stem.clone()
    }
}

/// Dibuja una casilla estilo Windows 11.
pub(super) fn paint_check(ui: &egui::Ui, rect: egui::Rect, on: bool, pal: &Palette, faint: bool) {
    let r = egui::Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
    if on {
        ui.painter().rect_filled(r, Rounding::same(4.0), pal.accent);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "✔",
            FontId::proportional(11.0),
            Color32::WHITE,
        );
    } else {
        let c = if faint { pal.border } else { pal.text_dim };
        ui.painter()
            .rect_stroke(r, Rounding::same(4.0), Stroke::new(1.2_f32, c));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Col {
    Check,
    Name,
    Ext,
    Type,
    Size,
    Modified,
    Created,
    Perms,
    Location,
}

pub(super) fn visible_columns(cfg: &Config, searching: bool) -> Vec<Col> {
    let mut v = Vec::new();
    if cfg.checkboxes {
        v.push(Col::Check);
    }
    v.push(Col::Name);
    if cfg.col_ext {
        v.push(Col::Ext);
    }
    if cfg.col_type {
        v.push(Col::Type);
    }
    if cfg.col_size {
        v.push(Col::Size);
    }
    if cfg.col_modified {
        v.push(Col::Modified);
    }
    if cfg.col_created {
        v.push(Col::Created);
    }
    if cfg.col_perms {
        v.push(Col::Perms);
    }
    if searching {
        v.push(Col::Location);
    }
    v
}

/// Menú de columnas (clic derecho en el encabezado).
pub(super) fn columns_menu(ui: &mut egui::Ui, cfg: &Config, toggles: &mut Vec<u8>) {
    ui.label(RichText::new("Columnas").small().weak());
    for (k, label, on) in [
        (0u8, "Extensión", cfg.col_ext),
        (1, "Tipo", cfg.col_type),
        (2, "Tamaño", cfg.col_size),
        (3, "Fecha de modificación", cfg.col_modified),
        (4, "Fecha de creación", cfg.col_created),
        (5, "Permisos", cfg.col_perms),
    ] {
        let mut v = on;
        if ui.checkbox(&mut v, label).clicked() {
            toggles.push(k);
        }
    }
    ui.separator();
    let mut fs = cfg.folder_sizes;
    if ui
        .checkbox(&mut fs, "Calcular tamaño de carpetas")
        .clicked()
    {
        toggles.push(10);
    }
    let mut cb = cfg.checkboxes;
    if ui.checkbox(&mut cb, "Casillas de selección").clicked() {
        toggles.push(11);
    }
}

/// Caja de texto para renombrar en la misma fila. Devuelve Some(Some(nombre)) al confirmar,
/// Some(None) al cancelar, None mientras se escribe.
pub(super) fn rename_box(
    ui: &mut egui::Ui,
    ren: &mut (PathBuf, String, bool),
    is_dir: bool,
    width: f32,
) -> Option<Option<String>> {
    let id = ui.id().with(("rename", &ren.0));
    let r = ui.add(
        egui::TextEdit::singleline(&mut ren.1)
            .id(id)
            .desired_width(width)
            .margin(vec2(4.0, 2.0)),
    );
    if ren.2 {
        r.request_focus();
        let stem_len = fsmodel::split_name(&ren.1, is_dir).0.chars().count();
        if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(stem_len),
            )));
            st.store(ui.ctx(), id);
        }
        ren.2 = false;
        return None;
    }
    if r.lost_focus() {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return Some(None);
        }
        return Some(Some(ren.1.trim().to_string()));
    }
    None
}

pub(super) fn details_view(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
) -> Vec<(PathBuf, egui::Rect)> {
    let pal = pc.pal;
    let cfg = pc.cfg;
    let dark = pal.dark;
    let searching = pane.searching_mode;
    let remote = online::is_remote(&pane.path);
    let row_h = 26.0;
    let avail_h = ui.available_height();
    let cols = visible_columns(cfg, searching);

    // Anchos iniciales proporcionales al panel (se recalculan si el panel o las columnas cambian)
    let w = ui.available_width() - if cfg.checkboxes { 36.0 } else { 8.0 } - 16.0;
    let sig = w + cols.len() as f32 * 10_000.0;
    let reset = (pane.table_width - sig).abs() > 80.0;
    pane.table_width = sig;
    let mut tb = TableBuilder::new(ui)
        .striped(false)
        .resizable(true)
        .drag_to_scroll(false)
        .sense(Sense::click_and_drag())
        .cell_layout(Layout::left_to_right(Align::Center))
        .min_scrolled_height(0.0)
        .max_scroll_height(avail_h)
        .auto_shrink([false, true]);
    let f = |pct: f32, min: f32| (w * pct).max(min);
    let last = cols.len() - 1;
    for (k, c) in cols.iter().enumerate() {
        let col = match c {
            Col::Check => Column::exact(28.0),
            _ if k == last => Column::remainder().at_least(60.0).clip(true),
            Col::Name => Column::initial(f(0.36, 150.0)).at_least(100.0).clip(true),
            Col::Ext => Column::initial(f(0.08, 46.0)).at_least(30.0).clip(true),
            Col::Type => Column::initial(f(0.18, 80.0)).at_least(40.0).clip(true),
            Col::Size => Column::initial(f(0.10, 70.0)).at_least(40.0).clip(true),
            Col::Modified | Col::Created => {
                Column::initial(f(0.16, 120.0)).at_least(60.0).clip(true)
            }
            Col::Perms => Column::initial(90.0).at_least(60.0).clip(true),
            Col::Location => Column::initial(f(0.3, 120.0)).at_least(80.0).clip(true),
        };
        tb = tb.column(col);
    }
    if reset {
        tb.reset();
    }
    if let Some(r) = pane.scroll_to_row.take() {
        tb = tb.scroll_to_row(r, None);
    }

    let mut sort_click: Option<SortKey> = None;
    let mut check_all: Option<bool> = None;
    let mut col_toggles: Vec<u8> = Vec::new();
    let all_selected = !pane.order.is_empty() && pane.selected.len() >= pane.order.len();
    let (cur_sort, asc) = (pane.sort, pane.asc);

    let header = |ui: &mut egui::Ui,
                  label: &str,
                  key: Option<SortKey>,
                  right: bool,
                  sort_click: &mut Option<SortKey>|
     -> egui::Response {
        let rect = ui.max_rect();
        let resp = ui.interact(rect, ui.id().with(label), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, Rounding::same(3.0), pal.hover);
        }
        let active = key.is_some() && cur_sort == key.unwrap();
        let arrow = if active {
            if asc { " ⏶" } else { " ⏷" }
        } else {
            ""
        };
        let text = format!("{label}{arrow}");
        let (pos, al) = if right {
            (rect.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER)
        } else {
            (rect.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER)
        };
        let color = if active { pal.accent } else { pal.text_dim };
        ui.painter()
            .text(pos, al, text, FontId::proportional(13.0), color);
        if resp.clicked()
            && let Some(k) = key
        {
            *sort_click = Some(k);
        }
        resp
    };

    let mut row_events: Vec<(usize, egui::Response, Option<egui::Rect>)> = Vec::new();
    let mut header_toggles: Vec<(String, Option<Vec<usize>>)> = Vec::new();
    let mut hovered_folder: Option<PathBuf> = None;
    let mut renaming = pane.renaming.take();
    let mut rename_result: Option<Option<String>> = None;

    let table = tb.header(28.0, |mut h| {
        for c in &cols {
            h.col(|ui| {
                let r = match c {
                    Col::Check => {
                        let rect = ui.max_rect();
                        let r = ui.interact(rect, ui.id().with("checkall"), Sense::click());
                        paint_check(ui, rect, all_selected, pal, false);
                        if r.clicked() {
                            check_all = Some(!all_selected);
                        }
                        r
                    }
                    Col::Name => {
                        header(ui, "Nombre", Some(SortKey::Nombre), false, &mut sort_click)
                    }
                    Col::Ext => {
                        header(ui, "Ext.", Some(SortKey::Extension), false, &mut sort_click)
                    }
                    Col::Type => header(ui, "Tipo", Some(SortKey::Tipo), false, &mut sort_click),
                    Col::Size => header(ui, "Tamaño", Some(SortKey::Tamano), true, &mut sort_click),
                    Col::Modified => header(
                        ui,
                        "Modificado",
                        Some(SortKey::Modificado),
                        false,
                        &mut sort_click,
                    ),
                    Col::Created => {
                        header(ui, "Creado", Some(SortKey::Creado), false, &mut sort_click)
                    }
                    Col::Perms => header(ui, "Permisos", None, false, &mut sort_click),
                    Col::Location => header(
                        ui,
                        "Ubicación",
                        Some(SortKey::Ubicacion),
                        false,
                        &mut sort_click,
                    ),
                };
                r.context_menu(|ui| columns_menu(ui, cfg, &mut col_toggles));
            });
        }
    });

    let mut row_to_pos: Vec<Option<usize>> = Vec::with_capacity(pane.rows.len());
    {
        let mut k = 0;
        for r in &pane.rows {
            match r {
                Row::Item(_) => {
                    row_to_pos.push(Some(k));
                    k += 1;
                }
                _ => row_to_pos.push(None),
            }
        }
    }
    let cut_set: std::collections::HashSet<&PathBuf> = match pc.clip {
        Some((v, TransferMode::Move)) => v.iter().collect(),
        _ => Default::default(),
    };
    let sizes_on = cfg.folder_sizes && !remote && !searching;

    table.body(|body| {
        body.rows(row_h, pane.rows.len(), |mut row| {
            let ri = row.index();
            match &pane.rows[ri] {
                Row::Header {
                    key,
                    label,
                    count,
                    size,
                    collapsed,
                    items,
                } => {
                    let all_in = items
                        .iter()
                        .all(|&i| pane.selected.contains(&pane.source()[i].path));
                    let mut chk_rect = None;
                    for c in &cols {
                        row.col(|ui| match c {
                            Col::Check => {
                                chk_rect = Some(ui.max_rect());
                                paint_check(
                                    ui,
                                    ui.max_rect(),
                                    all_in && !items.is_empty(),
                                    pal,
                                    true,
                                );
                            }
                            Col::Name => {
                                let arrow = if *collapsed { "⏵" } else { "⏷" };
                                ui.label(
                                    RichText::new(format!("{arrow}  {label}"))
                                        .strong()
                                        .color(pal.accent),
                                );
                                ui.label(RichText::new(format!("  ({count})")).color(pal.text_dim));
                            }
                            Col::Size => {
                                if *size > 0 {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(fmt_size(*size))
                                                .color(pal.text_dim)
                                                .small(),
                                        );
                                    });
                                }
                            }
                            _ => {
                                let r = ui.max_rect();
                                ui.painter().hline(
                                    r.x_range(),
                                    r.center().y,
                                    Stroke::new(1.0_f32, pal.border),
                                );
                            }
                        });
                    }
                    let resp = row.response();
                    if resp.clicked() {
                        let on_check = chk_rect
                            .zip(resp.interact_pointer_pos())
                            .map(|(r, p)| r.contains(p))
                            .unwrap_or(false);
                        header_toggles.push((
                            key.clone(),
                            if on_check { Some(items.clone()) } else { None },
                        ));
                    }
                }
                Row::Item(i) => {
                    let e = &pane.source()[*i];
                    let pos = row_to_pos[ri].unwrap_or(0);
                    let sel = pane.selected.contains(&e.path);
                    row.set_selected(sel);
                    let dimmed = e.hidden || cut_set.contains(&e.path);
                    let text_color = if dimmed {
                        pal.text_dim
                    } else {
                        pal.header_text
                    };
                    let mut chk_rect = None;
                    let mut name_resp = None;
                    for c in &cols {
                        let (_, r) = row.col(|ui| match c {
                            Col::Check => {
                                chk_rect = Some(ui.max_rect());
                                let hovered = ui.rect_contains_pointer(
                                    ui.max_rect()
                                        .expand2(vec2(2000.0, 0.0))
                                        .intersect(ui.clip_rect()),
                                );
                                if sel || hovered {
                                    paint_check(ui, ui.max_rect(), sel, pal, false);
                                }
                            }
                            Col::Name => {
                                let icon_color = if dimmed {
                                    e.category.color(dark).gamma_multiply(0.5)
                                } else {
                                    e.category.color(dark)
                                };
                                if let Some(t) = pc.tags.get(&e.path) {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.5, tags::color(t));
                                }
                                ui.label(
                                    RichText::new(e.category.icon())
                                        .size(16.0)
                                        .color(icon_color),
                                );
                                match renaming.as_mut().filter(|r| r.0 == e.path) {
                                    Some(ren) => {
                                        let w = ui.available_width() - 4.0;
                                        if let Some(res) = rename_box(ui, ren, e.is_dir, w) {
                                            rename_result = Some(res);
                                        }
                                    }
                                    None => {
                                        let mut name =
                                            RichText::new(display_name(e, cfg)).color(text_color);
                                        if pane.cursor == Some(pos) && pc.is_active {
                                            name = name.underline();
                                        }
                                        ui.label(name);
                                        if e.is_symlink {
                                            ui.label(
                                                RichText::new("↗").small().color(pal.text_dim),
                                            );
                                        }
                                    }
                                }
                            }
                            Col::Ext => {
                                if !e.ext.is_empty() {
                                    ui.label(
                                        RichText::new(&e.ext)
                                            .color(e.category.color(dark))
                                            .monospace(),
                                    );
                                }
                            }
                            Col::Type => {
                                ui.label(RichText::new(type_description(e)).color(pal.text_dim));
                            }
                            Col::Size => {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !e.is_dir {
                                        ui.label(
                                            RichText::new(fmt_size(e.size)).color(pal.text_dim),
                                        );
                                    } else if pane.sized.contains(&e.path) {
                                        ui.label(
                                            RichText::new(fmt_size(e.size))
                                                .color(pal.text_dim)
                                                .italics(),
                                        );
                                    } else if sizes_on && !e.is_symlink {
                                        ui.label(RichText::new("…").color(pal.text_dim));
                                    }
                                });
                            }
                            Col::Modified => {
                                ui.label(RichText::new(fmt_time(e.modified)).color(pal.text_dim));
                            }
                            Col::Created => {
                                ui.label(RichText::new(fmt_time(e.created)).color(pal.text_dim));
                            }
                            Col::Perms => {
                                ui.label(
                                    RichText::new(fmt_mode(e.mode, e.is_dir))
                                        .monospace()
                                        .color(pal.text_dim),
                                );
                            }
                            Col::Location => {
                                let loc = e
                                    .path
                                    .parent()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default();
                                ui.label(RichText::new(loc).color(pal.text_dim));
                            }
                        });
                        if *c == Col::Name {
                            name_resp = Some(r);
                        }
                    }
                    let resp = row.response();
                    if pc.dragging && e.is_dir && resp.contains_pointer() {
                        hovered_folder = Some(e.path.clone());
                        if let Some(nr) = &name_resp {
                            ui_highlight(nr, pal);
                        }
                    }
                    row_events.push((pos, resp, chk_rect));
                }
            }
        });
    });

    match rename_result {
        Some(Some(new)) => {
            if let Some((old, _, _)) = renaming.take() {
                actions.push(Action::RenameTo(old, new));
            }
        }
        Some(None) => renaming = None,
        None => {}
    }
    pane.renaming = renaming;

    if let Some(k) = sort_click {
        if pane.sort == k {
            pane.asc = !pane.asc;
        } else {
            pane.sort = k;
            pane.asc = !matches!(k, SortKey::Modificado | SortKey::Creado | SortKey::Tamano);
        }
        pane.dirty = true;
    }
    if let Some(on) = check_all {
        if on {
            pane.select_all()
        } else {
            pane.selected.clear()
        }
    }
    for t in col_toggles {
        actions.push(Action::ToggleColumn(t));
    }
    for (key, items) in header_toggles {
        match items {
            Some(items) => {
                let paths: Vec<PathBuf> = items
                    .iter()
                    .map(|&i| pane.source()[i].path.clone())
                    .collect();
                let all_in = paths.iter().all(|p| pane.selected.contains(p));
                for p in paths {
                    if all_in {
                        pane.selected.remove(&p);
                    } else {
                        pane.selected.insert(p);
                    }
                }
            }
            None => pane.toggle_group(&key),
        }
    }
    if let Some(f) = hovered_folder {
        *pc.drop_target = Some(f);
    }
    handle_item_events(ui, pane, pc, actions, row_events)
}

pub(super) fn ui_highlight(r: &egui::Response, pal: &Palette) {
    r.ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("droph"),
        ))
        .rect_stroke(
            r.rect.expand(1.0),
            Rounding::same(4.0),
            Stroke::new(1.5_f32, pal.accent),
        );
}

/// Clics, doble clic, menú contextual y arrastre — compartido entre Detalles e Iconos.
/// Devuelve el rectángulo de cada elemento visible (para la selección con rectángulo).
pub(super) fn handle_item_events(
    ui: &egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
    events: Vec<(usize, egui::Response, Option<egui::Rect>)>,
) -> Vec<(PathBuf, egui::Rect)> {
    let m = ui.input(|i| i.modifiers);
    let idx = pc.idx;
    let mut rects = Vec::with_capacity(events.len());
    for (pos, resp, chk) in events {
        let Some(&i) = pane.order.get(pos) else {
            continue;
        };
        let path = pane.source()[i].path.clone();
        rects.push((path.clone(), resp.rect));
        let on_check = || {
            chk.zip(resp.interact_pointer_pos())
                .map(|(r, p)| r.contains(p))
                .unwrap_or(false)
        };
        if resp.double_clicked() {
            actions.push(Action::Open(idx, path.clone()));
        } else if resp.clicked() {
            if pc.cfg.checkboxes && on_check() {
                pane.toggle_check(pos);
            } else {
                pane.click_item(pos, m.command, m.shift);
            }
        } else if resp.middle_clicked() && path.is_dir() {
            actions.push(Action::NewTab(path.clone()));
        }
        if resp.secondary_clicked() && !pane.selected.contains(&path) {
            pane.click_item(pos, false, false);
        }
        if resp.drag_started() {
            if !pane.selected.contains(&path) {
                pane.click_item(pos, false, false);
            }
            *pc.start_drag = Some(pane.selected_paths());
        }
        resp.context_menu(|ui| item_menu(ui, pane, pc, actions));
    }
    rects
}

pub(super) fn item_menu(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
) {
    let idx = pc.idx;
    let sel = pane.selected_paths();
    if sel.is_empty() {
        ui.close_menu();
        return;
    }
    let single = sel.len() == 1;
    let first = sel[0].clone();
    let first_is_dir = first.is_dir();
    let is_trash = pane.is_trash();
    let mut close = false;
    macro_rules! item {
        ($label:expr, $act:expr) => {
            if ui.button($label).clicked() {
                actions.push($act);
                close = true;
            }
        };
    }
    if is_trash {
        item!("♻  Restaurar", Action::Restore(sel.clone()));
        item!("❌  Eliminar permanentemente", Action::Delete(sel.clone()));
        ui.separator();
        item!("ℹ  Propiedades", Action::Props(sel.clone()));
        if close {
            ui.close_menu();
        }
        return;
    }
    item!(
        if first_is_dir && single {
            "📂  Abrir"
        } else {
            "▶  Abrir"
        },
        Action::Open(idx, first.clone())
    );
    if !pane.is_trash() {
        if pane
            .mime_cache
            .as_ref()
            .map(|c| c.0 != first)
            .unwrap_or(true)
        {
            let mime = apps::mime_of(&first);
            let def = apps::default_app(&mime);
            pane.mime_cache = Some((first.clone(), mime, def));
        }
        let (_, mime, def) = pane.mime_cache.clone().unwrap();
        ui.menu_button("🔀  Abrir con", |ui| {
            let mut rec: Vec<&apps::DesktopApp> =
                pc.apps.iter().filter(|a| apps::handles(a, &mime)).collect();
            rec.sort_by_key(|a| (Some(&a.id) != def.as_ref(), a.name.to_lowercase()));
            if rec.is_empty() {
                ui.label(RichText::new("Sin aplicaciones sugeridas").weak());
            }
            for a in rec.into_iter().take(10) {
                let label = if Some(&a.id) == def.as_ref() {
                    format!("{}  ✔", a.name)
                } else {
                    a.name.clone()
                };
                if ui.button(label).clicked() {
                    actions.push(Action::OpenWithApp(a.id.clone(), sel.clone()));
                    close = true;
                }
            }
            ui.separator();
            if ui.button("Otra aplicación…").clicked() {
                actions.push(Action::OpenWith(sel.clone()));
                close = true;
            }
        });
    }
    if single && first_is_dir {
        item!("📑  Abrir en pestaña nueva", Action::NewTab(first.clone()));
        if pc.cfg.dual {
            item!(
                "⊞  Abrir en el otro panel",
                Action::OpenInOther(first.clone())
            );
        }
        item!("🖥  Abrir terminal aquí", Action::Terminal(first.clone()));
    }
    if single && !first_is_dir {
        item!(
            "📝  Abrir con editor de texto",
            Action::OpenEditor(first.clone())
        );
    }
    if pane.searching_mode
        && single
        && let Some(parent) = first.parent()
    {
        item!(
            "📍  Abrir ubicación del archivo",
            Action::Navigate(idx, parent.to_path_buf())
        );
    }
    ui.separator();
    item!("✂  Cortar", Action::Cut(sel.clone()));
    item!("🗐  Copiar", Action::Copy(sel.clone()));
    if single && first_is_dir && pc.clip.is_some() {
        item!("📋  Pegar dentro", Action::Paste(first.clone()));
    }
    if pc.cfg.dual {
        ui.separator();
        item!(
            "➡  Copiar al otro panel",
            Action::ToOther(sel.clone(), TransferMode::Copy)
        );
        item!(
            "➡  Mover al otro panel",
            Action::ToOther(sel.clone(), TransferMode::Move)
        );
    }
    ui.separator();
    if single {
        item!("✏  Cambiar nombre   (F2)", Action::Rename(first.clone()));
    } else {
        item!("✏  Renombrado masivo   (F2)", Action::Bulk(sel.clone()));
    }
    ui.menu_button("📦  Comprimir", |ui| {
        if ui.button("Carpeta comprimida .zip").clicked() {
            actions.push(Action::Compress(sel.clone(), true));
            close = true;
        }
        if ui.button("Archivo .tar.gz").clicked() {
            actions.push(Action::Compress(sel.clone(), false));
            close = true;
        }
    });
    if single
        && fsmodel::category_for(
            &pane
                .source()
                .iter()
                .find(|e| e.path == first)
                .map(|e| e.ext.clone())
                .unwrap_or_default(),
            false,
            0,
        ) == Category::Comprimido
    {
        item!("📤  Extraer aquí", Action::Extract(first.clone()));
    }
    item!("🔗  Copiar ruta", Action::CopyPath(sel.clone()));
    ui.menu_button("🏷  Etiqueta", |ui| {
        let current = pc.tags.get(&first);
        for (t, (name, _)) in tags::TAGS.iter().enumerate() {
            let t = t as u8;
            let (r, resp) = ui.allocate_exact_size(vec2(170.0, 24.0), Sense::click());
            if resp.hovered() {
                ui.painter()
                    .rect_filled(r, Rounding::same(4.0), pc.pal.hover);
            }
            ui.painter()
                .circle_filled(pos2(r.left() + 12.0, r.center().y), 6.0, tags::color(t));
            let mark = if current == Some(t) { "  ✔" } else { "" };
            ui.painter().text(
                pos2(r.left() + 26.0, r.center().y),
                Align2::LEFT_CENTER,
                format!("{name}{mark}"),
                FontId::proportional(13.5),
                pc.pal.header_text,
            );
            if resp.clicked() {
                actions.push(Action::SetTag(sel.clone(), Some(t)));
                close = true;
            }
        }
        ui.separator();
        if ui.button("Quitar etiqueta").clicked() {
            actions.push(Action::SetTag(sel.clone(), None));
            close = true;
        }
    });
    if single && first_is_dir {
        item!("📊  Analizar espacio", Action::AnalyzeSpace(first.clone()));
        item!(
            "🛡  Abrir como administrador",
            Action::AdminOpen(first.clone())
        );
    } else if single {
        item!(
            "🛡  Editar como administrador",
            Action::AdminEdit(first.clone())
        );
    }
    if single && first_is_dir {
        if pc.cfg.favorites.contains(&first) {
            item!(
                "⭐  Desanclar de Acceso rápido",
                Action::Unpin(first.clone())
            );
        } else {
            item!("⭐  Anclar a Acceso rápido", Action::Pin(first.clone()));
        }
    }
    ui.separator();
    item!(
        "🗑  Enviar a la papelera   (Supr)",
        Action::Trash(sel.clone())
    );
    item!(
        "❌  Eliminar permanentemente   (Mayús+Supr)",
        Action::Delete(sel.clone())
    );
    ui.separator();
    item!("ℹ  Propiedades   (Alt+Enter)", Action::Props(sel.clone()));
    if close {
        ui.close_menu();
    }
}

pub(super) fn background_menu(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
) {
    let here = pane.path.clone();
    let mut close = false;
    if !pane.searching_mode {
        ui.menu_button("➕  Nuevo", |ui| {
            if ui.button("📁  Carpeta").clicked() {
                actions.push(Action::NewFolder(here.clone()));
                close = true;
            }
            if ui.button("📄  Documento de texto").clicked() {
                actions.push(Action::NewFile(here.clone()));
                close = true;
            }
        });
        if ui
            .add_enabled(pc.clip.is_some(), egui::Button::new("📋  Pegar"))
            .clicked()
        {
            actions.push(Action::Paste(here.clone()));
            close = true;
        }
        ui.separator();
    }
    ui.menu_button("👁  Ver", |ui| {
        if ui
            .radio(pane.view == ViewMode::Detalles, "Detalles")
            .clicked()
        {
            pane.view = ViewMode::Detalles;
            close = true;
        }
        if ui.radio(pane.view == ViewMode::Iconos, "Iconos").clicked() {
            pane.view = ViewMode::Iconos;
            close = true;
        }
    });
    ui.menu_button("↕  Ordenar por", |ui| {
        for k in [
            SortKey::Nombre,
            SortKey::Extension,
            SortKey::Tipo,
            SortKey::Tamano,
            SortKey::Modificado,
            SortKey::Creado,
        ] {
            if ui.radio(pane.sort == k, k.label()).clicked() {
                pane.sort = k;
                pane.dirty = true;
                close = true;
            }
        }
        ui.separator();
        if ui.radio(pane.asc, "Ascendente").clicked() {
            pane.asc = true;
            pane.dirty = true;
            close = true;
        }
        if ui.radio(!pane.asc, "Descendente").clicked() {
            pane.asc = false;
            pane.dirty = true;
            close = true;
        }
    });
    ui.menu_button("📚  Agrupar por", |ui| {
        for g in [
            GroupBy::Ninguno,
            GroupBy::Tipo,
            GroupBy::Extension,
            GroupBy::Fecha,
            GroupBy::Tamano,
            GroupBy::Letra,
        ] {
            if ui.radio(pane.group == g, g.label()).clicked() {
                pane.group = g;
                pane.collapsed.clear();
                pane.dirty = true;
                close = true;
            }
        }
    });
    if ui.button("🔄  Actualizar   (F5)").clicked() {
        pane.load();
        close = true;
    }
    if ui.button("☑  Seleccionar todo").clicked() {
        pane.select_all();
        close = true;
    }
    ui.separator();
    if ui.button("📊  Analizar espacio").clicked() {
        actions.push(Action::AnalyzeSpace(here.clone()));
        close = true;
    }
    if ui.button("🗐  Buscar duplicados").clicked() {
        actions.push(Action::FindDuplicates(here.clone()));
        close = true;
    }
    if ui.button("🛡  Abrir como administrador").clicked() {
        actions.push(Action::AdminOpen(here.clone()));
        close = true;
    }
    if ui.button("🖥  Abrir terminal aquí   (F4)").clicked() {
        actions.push(Action::Terminal(here.clone()));
        close = true;
    }
    if ui.button("🔗  Copiar ruta de la carpeta").clicked() {
        actions.push(Action::CopyPath(vec![here.clone()]));
        close = true;
    }
    if !pc.cfg.favorites.contains(&here) && ui.button("⭐  Anclar a Acceso rápido").clicked() {
        actions.push(Action::Pin(here.clone()));
        close = true;
    }
    ui.separator();
    if ui.button("ℹ  Propiedades").clicked() {
        actions.push(Action::Props(vec![here.clone()]));
        close = true;
    }
    if close {
        ui.close_menu();
    }
}

pub(super) fn icons_view(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    pc: &mut PaneCtx,
    actions: &mut Vec<Action>,
) -> Vec<(PathBuf, egui::Rect)> {
    let pal = pc.pal;
    let cfg = pc.cfg;
    let dark = pal.dark;
    let icon = cfg.icon_size;
    let tile = vec2(icon + 36.0, icon + 52.0);
    let thumb_px: u32 = if icon > 128.0 { 256 } else { 128 };
    let scroll_to = pane.scroll_to_row.take();
    let mut events: Vec<(usize, egui::Response, Option<egui::Rect>)> = Vec::new();
    let mut header_clicks: Vec<String> = Vec::new();
    let mut hovered_folder: Option<PathBuf> = None;
    let cut_set: std::collections::HashSet<PathBuf> = match pc.clip {
        Some((v, TransferMode::Move)) => v.iter().cloned().collect(),
        _ => Default::default(),
    };
    let mut renaming = pane.renaming.take();
    let mut rename_result: Option<Option<String>> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .drag_to_scroll(false)
        .id_salt("icons")
        .show(ui, |ui| {
            let width = ui.available_width() - 16.0;
            let cols = ((width / (tile.x + 6.0)).floor() as usize).max(1);
            pane.grid_cols = cols;
            ui.add_space(6.0);
            let mut k = 0usize; // posición en `order`
            let mut ri = 0usize;
            while ri < pane.rows.len() {
                match &pane.rows[ri] {
                    Row::Header {
                        key,
                        label,
                        count,
                        collapsed,
                        ..
                    } => {
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
                        let arrow = if *collapsed { "⏵" } else { "⏷" };
                        ui.painter().text(
                            rect.left_center() + vec2(10.0, 0.0),
                            Align2::LEFT_CENTER,
                            format!("{arrow}  {label}  ({count})"),
                            FontId::proportional(14.0),
                            pal.accent,
                        );
                        ui.painter().hline(
                            rect.x_range(),
                            rect.bottom() - 2.0,
                            Stroke::new(1.0_f32, pal.border),
                        );
                        if resp.clicked() {
                            header_clicks.push(key.clone());
                        }
                        if scroll_to == Some(ri) {
                            ui.scroll_to_rect(rect, None);
                        }
                        ri += 1;
                    }
                    Row::Item(_) => {
                        // Una fila de la cuadrícula
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut c = 0;
                            while c < cols && ri < pane.rows.len() {
                                let Row::Item(i) = pane.rows[ri] else { break };
                                let e = &pane.source()[i];
                                let sel = pane.selected.contains(&e.path);
                                let (rect, resp) =
                                    ui.allocate_exact_size(tile, Sense::click_and_drag());
                                if scroll_to == Some(ri) {
                                    ui.scroll_to_rect(rect, None);
                                }
                                let mut chk = None;
                                if ui.is_rect_visible(rect) {
                                    let hovered = resp.hovered();
                                    if sel {
                                        ui.painter().rect(
                                            rect,
                                            Rounding::same(6.0),
                                            pal.selected,
                                            Stroke::new(1.0_f32, pal.accent),
                                        );
                                    } else if hovered {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(6.0),
                                            pal.hover,
                                        );
                                    }
                                    let img_rect = egui::Rect::from_min_size(
                                        rect.min + vec2(18.0, 8.0),
                                        vec2(icon, icon),
                                    );
                                    let dim = e.hidden || cut_set.contains(&e.path);
                                    let mut drew = false;
                                    if !e.is_dir
                                        && thumbs::can_thumb(&e.ext)
                                        && let Some(tex) = pc.thumbs.get(&e.path, thumb_px)
                                    {
                                        let s = tex.size_vec2();
                                        let sc = (icon / s.x).min(icon / s.y);
                                        let r =
                                            egui::Rect::from_center_size(img_rect.center(), s * sc);
                                        let tint = if dim {
                                            Color32::from_white_alpha(120)
                                        } else {
                                            Color32::WHITE
                                        };
                                        ui.painter().image(
                                            tex.id(),
                                            r,
                                            egui::Rect::from_min_max(
                                                pos2(0.0, 0.0),
                                                pos2(1.0, 1.0),
                                            ),
                                            tint,
                                        );
                                        drew = true;
                                    }
                                    if !drew {
                                        let col = if dim {
                                            e.category.color(dark).gamma_multiply(0.5)
                                        } else {
                                            e.category.color(dark)
                                        };
                                        ui.painter().text(
                                            img_rect.center(),
                                            Align2::CENTER_CENTER,
                                            e.category.icon(),
                                            FontId::proportional(icon * 0.62),
                                            col,
                                        );
                                        if !e.ext.is_empty() && icon >= 64.0 {
                                            ui.painter().text(
                                                img_rect.center_bottom() - vec2(0.0, 4.0),
                                                Align2::CENTER_BOTTOM,
                                                e.ext.to_uppercase(),
                                                FontId::monospace(10.0),
                                                pal.text_dim,
                                            );
                                        }
                                    }
                                    match renaming.as_mut().filter(|r| r.0 == e.path) {
                                        Some(ren) => {
                                            let nr = egui::Rect::from_min_size(
                                                pos2(rect.left() + 2.0, img_rect.bottom() + 4.0),
                                                vec2(tile.x - 4.0, 24.0),
                                            );
                                            let mut cu =
                                                ui.new_child(egui::UiBuilder::new().max_rect(nr));
                                            if let Some(res) =
                                                rename_box(&mut cu, ren, e.is_dir, tile.x - 10.0)
                                            {
                                                rename_result = Some(res);
                                            }
                                        }
                                        None => {
                                            let mut job = egui::text::LayoutJob::simple(
                                                display_name(e, cfg),
                                                FontId::proportional(13.0),
                                                if dim { pal.text_dim } else { pal.header_text },
                                                tile.x - 8.0,
                                            );
                                            job.wrap.max_rows = 2;
                                            job.halign = Align::Center;
                                            let galley = ui.fonts(|f| f.layout_job(job));
                                            ui.painter().galley(
                                                pos2(rect.center().x, img_rect.bottom() + 6.0),
                                                galley,
                                                pal.header_text,
                                            );
                                        }
                                    }
                                    if let Some(t) = pc.tags.get(&e.path) {
                                        ui.painter().circle_filled(
                                            rect.right_top() + vec2(-12.0, 12.0),
                                            6.0,
                                            tags::color(t),
                                        );
                                    }
                                    if cfg.checkboxes {
                                        let cr = egui::Rect::from_min_size(
                                            rect.min + vec2(4.0, 4.0),
                                            vec2(20.0, 20.0),
                                        );
                                        chk = Some(cr);
                                        if sel || hovered {
                                            paint_check(ui, cr, sel, pal, false);
                                        }
                                    }
                                    if pc.dragging && e.is_dir && resp.contains_pointer() {
                                        hovered_folder = Some(e.path.clone());
                                        ui.painter().rect_stroke(
                                            rect,
                                            Rounding::same(6.0),
                                            Stroke::new(2.0_f32, pal.accent),
                                        );
                                    }
                                }
                                let resp = resp.on_hover_text(format!(
                                    "{}\n{}\n{}",
                                    e.name,
                                    type_description(e),
                                    if e.is_dir {
                                        fmt_time(e.modified)
                                    } else {
                                        fmt_size(e.size)
                                    }
                                ));
                                events.push((k, resp, chk));
                                k += 1;
                                c += 1;
                                ri += 1;
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
            }
            ui.add_space(20.0);
        });
    match rename_result {
        Some(Some(new)) => {
            if let Some((old, _, _)) = renaming.take() {
                actions.push(Action::RenameTo(old, new));
            }
        }
        Some(None) => renaming = None,
        None => {}
    }
    pane.renaming = renaming;
    for key in header_clicks {
        pane.toggle_group(&key);
    }
    if let Some(f) = hovered_folder {
        *pc.drop_target = Some(f);
    }
    handle_item_events(ui, pane, pc, actions, events)
}
