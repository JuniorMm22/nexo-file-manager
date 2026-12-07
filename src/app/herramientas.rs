//! Ventanas de análisis de espacio y duplicados.

use super::*;
use crate::fsmodel::{self};
use crate::theme::{self};
use crate::tools;
use eframe::egui::{self, Align2, Color32, FontId, Id, RichText, Rounding, Sense, Stroke, vec2};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

// ================================================================ ventanas de herramientas

pub(super) fn space_color(node: &tools::Node, i: usize, dark: bool) -> Color32 {
    if node.is_dir {
        // Carpetas: tonos azules alternados
        let blues = [
            (0x1e, 0x6f, 0xd9),
            (0x15, 0x93, 0xc4),
            (0x3a, 0x5b, 0xc7),
            (0x0d, 0x7f, 0x9f),
            (0x4a, 0x7b, 0xe0),
            (0x1b, 0x5e, 0x9e),
        ];
        let (r, g, b) = blues[i % blues.len()];
        let c = Color32::from_rgb(r, g, b);
        if dark {
            c
        } else {
            theme::blend(c, Color32::WHITE, 0.15)
        }
    } else {
        let (_, ext) = fsmodel::split_name(&node.name, false);
        fsmodel::category_for(&ext, false, 0).color(dark)
    }
}

impl ExploraApp {
    pub(super) fn ui_space(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(mut sv) = self.space.take() else {
            return;
        };
        let mut open = true;
        let pal = self.pal.clone();
        egui::Window::new("📊 Uso de espacio")
            .open(&mut open)
            .default_size([980.0, 620.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if !sv.state.done.load(Ordering::Relaxed) {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.heading("Analizando…");
                        ui.label(format!(
                            "{} en {} archivos",
                            fmt_size(sv.state.scanned_bytes.load(Ordering::Relaxed)),
                            sv.state.scanned_files.load(Ordering::Relaxed)
                        ));
                        let cur = sv.state.current.lock().unwrap().clone();
                        ui.label(RichText::new(cur).small().color(pal.text_dim));
                        ui.add_space(10.0);
                        if ui.button("Cancelar").clicked() {
                            sv.state.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    return;
                }
                let mut result = sv.state.result.lock().unwrap();
                let Some(root) = result.as_mut() else { return };
                // ----- migas
                let mut go_to: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!sv.trail.is_empty(), egui::Button::new("⬆"))
                        .on_hover_text("Subir")
                        .clicked()
                    {
                        go_to = Some(sv.trail.len() - 1);
                    }
                    if ui.link(RichText::new(&root.name).strong()).clicked() {
                        go_to = Some(0);
                    }
                    let mut n: &tools::Node = root;
                    for (k, &i) in sv.trail.iter().enumerate() {
                        let Some(c) = n.children.get(i) else { break };
                        ui.label(RichText::new("›").color(pal.text_dim));
                        if ui.link(&c.name).clicked() {
                            go_to = Some(k + 1);
                        }
                        n = c;
                    }
                });
                if let Some(k) = go_to {
                    sv.trail.truncate(k);
                    sv.selected = None;
                }
                let node = root.at(&sv.trail);
                let total = node.size.max(1);
                ui.label(
                    RichText::new(format!(
                        "{} · {} archivos · {} elementos",
                        fmt_size(node.size),
                        node.files,
                        node.children.len()
                    ))
                    .color(pal.text_dim),
                );
                ui.separator();

                let mut drill: Option<usize> = None;
                let mut trash: Option<usize> = None;
                let avail = ui.available_size();
                let list_w = (avail.x * 0.36).clamp(260.0, 420.0);
                ui.horizontal_top(|ui| {
                    // ----- mapa
                    let map_size = vec2(avail.x - list_w - 12.0, avail.y - 4.0);
                    let (rect, resp) = ui.allocate_exact_size(map_size, Sense::click());
                    let sizes: Vec<u64> = node.children.iter().map(|c| c.size.max(1)).collect();
                    let rects = tools::squarify(&sizes, rect);
                    let hover = resp.hover_pos();
                    let mut hovered = None;
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, Rounding::same(4.0), pal.sidebar);
                    for (i, (c, r)) in node.children.iter().zip(&rects).enumerate() {
                        if r.width() < 1.0 || r.height() < 1.0 {
                            continue;
                        }
                        let inner = r.shrink(1.0);
                        let col = space_color(c, i, pal.dark);
                        let is_hover = hover.map(|h| r.contains(h)).unwrap_or(false);
                        if is_hover {
                            hovered = Some(i);
                        }
                        let fill = if Some(i) == sv.selected {
                            pal.accent
                        } else if is_hover {
                            theme::blend(col, Color32::WHITE, 0.25)
                        } else {
                            col
                        };
                        painter.rect_filled(inner, Rounding::same(3.0), fill);
                        // Un nivel más dentro de las carpetas grandes (como WizTree)
                        if c.is_dir
                            && inner.width() > 140.0
                            && inner.height() > 80.0
                            && !c.children.is_empty()
                        {
                            let sub = egui::Rect::from_min_max(
                                inner.min + vec2(3.0, 20.0),
                                inner.max - vec2(3.0, 3.0),
                            );
                            let ss: Vec<u64> = c.children.iter().map(|x| x.size.max(1)).collect();
                            for (j, (cc, rr)) in
                                c.children.iter().zip(tools::squarify(&ss, sub)).enumerate()
                            {
                                if rr.width() < 2.0 || rr.height() < 2.0 {
                                    continue;
                                }
                                let sc = theme::blend(space_color(cc, j, pal.dark), fill, 0.35);
                                painter.rect_filled(rr.shrink(0.5), Rounding::same(2.0), sc);
                                if rr.width() > 70.0 && rr.height() > 18.0 {
                                    painter.text(
                                        rr.left_top() + vec2(4.0, 3.0),
                                        Align2::LEFT_TOP,
                                        &cc.name,
                                        FontId::proportional(11.0),
                                        Color32::from_white_alpha(220),
                                    );
                                }
                            }
                        }
                        if inner.width() > 60.0 && inner.height() > 16.0 {
                            let label = if inner.height() > 34.0
                                && !(c.is_dir && inner.width() > 140.0 && inner.height() > 80.0)
                            {
                                format!("{}\n{}", c.name, fmt_size(c.size))
                            } else {
                                format!("{}  {}", c.name, fmt_size(c.size))
                            };
                            let g = painter.layout(
                                label,
                                FontId::proportional(12.0),
                                Color32::WHITE,
                                inner.width() - 8.0,
                            );
                            painter.galley(inner.left_top() + vec2(4.0, 3.0), g, Color32::WHITE);
                        }
                    }
                    sv.hovered = hovered;
                    if let (Some(i), Some(h)) = (hovered, hover) {
                        let c = &node.children[i];
                        let pct = c.size as f64 / total as f64 * 100.0;
                        let tip = format!("{}\n{} · {:.1} %", c.name, fmt_size(c.size), pct);
                        let lp = ctx.layer_painter(egui::LayerId::new(
                            egui::Order::Tooltip,
                            Id::new("space_tip"),
                        ));
                        let g = lp.layout_no_wrap(tip, FontId::proportional(13.0), pal.header_text);
                        let r = egui::Rect::from_min_size(
                            h + vec2(14.0, 14.0),
                            g.size() + vec2(14.0, 10.0),
                        );
                        lp.rect(
                            r,
                            Rounding::same(5.0),
                            ctx.style().visuals.window_fill,
                            Stroke::new(1.0_f32, pal.border),
                        );
                        lp.galley(r.min + vec2(7.0, 5.0), g, pal.header_text);
                    }
                    if resp.clicked()
                        && let Some(i) = hovered
                    {
                        if node.children[i].is_dir && !node.children[i].children.is_empty() {
                            drill = Some(i);
                        } else {
                            sv.selected = Some(i);
                        }
                    }
                    if resp.secondary_clicked() {
                        sv.selected = hovered;
                    }

                    // ----- lista
                    ui.vertical(|ui| {
                        ui.set_width(list_w);
                        egui::ScrollArea::vertical()
                            .id_salt("space_list")
                            .max_height(avail.y - 50.0)
                            .show(ui, |ui| {
                                for (i, c) in node.children.iter().enumerate().take(300) {
                                    let pct = c.size as f32 / total as f32;
                                    let (r, resp) = ui.allocate_exact_size(
                                        vec2(list_w - 14.0, 34.0),
                                        Sense::click(),
                                    );
                                    if Some(i) == sv.selected {
                                        ui.painter().rect_filled(
                                            r,
                                            Rounding::same(4.0),
                                            pal.selected,
                                        );
                                    } else if resp.hovered() || sv.hovered == Some(i) {
                                        ui.painter().rect_filled(r, Rounding::same(4.0), pal.hover);
                                    }
                                    let icon = if c.is_dir { "📁" } else { "📄" };
                                    ui.painter().text(
                                        r.left_top() + vec2(6.0, 4.0),
                                        Align2::LEFT_TOP,
                                        format!("{icon} {}", c.name),
                                        FontId::proportional(13.0),
                                        pal.header_text,
                                    );
                                    ui.painter().text(
                                        r.right_top() + vec2(-6.0, 4.0),
                                        Align2::RIGHT_TOP,
                                        format!("{}  {:.1}%", fmt_size(c.size), pct * 100.0),
                                        FontId::proportional(12.0),
                                        pal.text_dim,
                                    );
                                    let bar = egui::Rect::from_min_size(
                                        r.left_bottom() + vec2(6.0, -8.0),
                                        vec2((r.width() - 12.0) * pct.max(0.005), 4.0),
                                    );
                                    ui.painter().rect_filled(
                                        bar,
                                        Rounding::same(2.0),
                                        space_color(c, i, pal.dark),
                                    );
                                    if resp.clicked() {
                                        sv.selected = Some(i);
                                    }
                                    if resp.double_clicked() && c.is_dir && !c.children.is_empty() {
                                        drill = Some(i);
                                    }
                                }
                            });
                        ui.separator();
                        let sel = sv.selected.and_then(|i| node.children.get(i));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    sel.is_some(),
                                    egui::Button::new("📍 Mostrar en el explorador"),
                                )
                                .clicked()
                            {
                                let c = sel.unwrap();
                                if c.is_dir {
                                    actions.push(Action::Navigate(0, c.path.clone()));
                                } else {
                                    actions.push(Action::Reveal(c.path.clone()));
                                }
                            }
                            let can_trash = sel.map(|c| !c.name.starts_with('(')).unwrap_or(false);
                            if ui
                                .add_enabled(can_trash, egui::Button::new("🗑 A la papelera"))
                                .clicked()
                            {
                                trash = sv.selected;
                            }
                        });
                    });
                });
                if let Some(i) = drill {
                    sv.trail.push(i);
                    sv.selected = None;
                }
                if let Some(i) = trash {
                    let path = node.children[i].path.clone();
                    actions.push(Action::Trash(vec![path]));
                    let trail = sv.trail.clone();
                    root.remove(&trail, i);
                    sv.selected = None;
                }
            });
        if open {
            self.space = Some(sv);
        } else {
            sv.state.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn ui_dups(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(mut dv) = self.dups.take() else {
            return;
        };
        let mut open = true;
        let pal = self.pal.clone();
        egui::Window::new("🗐 Archivos duplicados")
            .open(&mut open)
            .default_size([860.0, 580.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("En: {}", dv.root.display())).color(pal.text_dim));
                let groups = dv.state.groups.lock().unwrap().clone();
                let Some(mut groups) = groups else {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.label(dv.state.phase.lock().unwrap().clone());
                        let t = dv.state.total_files.load(Ordering::Relaxed);
                        if t > 0 {
                            let d = dv.state.done_files.load(Ordering::Relaxed);
                            ui.add(egui::ProgressBar::new(d as f32 / t as f32).desired_width(320.0).show_percentage());
                        }
                        if ui.button("Cancelar").clicked() {
                            dv.state.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    return;
                };
                // Quitar lo que ya no existe (por ejemplo, tras mandarlo a la papelera)
                for g in &mut groups {
                    g.retain(|p| p.exists());
                }
                groups.retain(|g| g.len() > 1);
                let size_of = |p: &PathBuf| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                // Si las fechas empatan, se conserva el que no parece copia («(2)», «copia»…)
                let looks_copy = |p: &PathBuf| {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    n.contains(" (") || n.contains("copia") || n.contains("copy") || n.contains("_copy")
                };
                let mtime = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
                if groups.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.heading("✔ No hay archivos duplicados");
                        ui.label(RichText::new("(se ignoran los archivos de menos de 1 KB)").color(pal.text_dim));
                    });
                    return;
                }
                let waste: u64 = groups.iter().map(|g| size_of(&g[0]) * (g.len() as u64 - 1)).sum();
                let marked_size: u64 = dv.marked.iter().filter(|p| p.exists()).map(size_of).sum();
                ui.label(RichText::new(format!(
                    "{} grupos · {} archivos repetidos · se pueden liberar {}",
                    groups.len(),
                    groups.iter().map(|g| g.len() - 1).sum::<usize>(),
                    fmt_size(waste)
                )).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Marcar todos menos el más antiguo").clicked() {
                        dv.marked.clear();
                        for g in &groups {
                            let keep = g.iter().min_by_key(|p| (mtime(p), looks_copy(p), p.as_os_str().len())).cloned();
                            dv.marked.extend(g.iter().filter(|p| Some(*p) != keep.as_ref()).cloned());
                        }
                    }
                    if ui.button("Marcar todos menos el más reciente").clicked() {
                        dv.marked.clear();
                        for g in &groups {
                            let keep = g.iter().max_by_key(|p| (mtime(p), !looks_copy(p), std::cmp::Reverse(p.as_os_str().len()))).cloned();
                            dv.marked.extend(g.iter().filter(|p| Some(*p) != keep.as_ref()).cloned());
                        }
                    }
                    if ui.button("Desmarcar todo").clicked() {
                        dv.marked.clear();
                    }
                    let n = dv.marked.iter().filter(|p| p.exists()).count();
                    let btn = egui::Button::new(RichText::new(format!("🗑 Enviar {n} marcados a la papelera ({})", fmt_size(marked_size))).color(Color32::WHITE))
                        .fill(Color32::from_rgb(0xc4, 0x2b, 0x1c));
                    if ui.add_enabled(n > 0, btn).clicked() {
                        let v: Vec<PathBuf> = dv.marked.drain().filter(|p| p.exists()).collect();
                        actions.push(Action::Trash(v));
                    }
                });
                ui.label(RichText::new("Consejo: nunca marques todas las copias de un grupo. Se puede deshacer con Ctrl+Z.").small().color(pal.text_dim));
                ui.separator();
                egui::ScrollArea::vertical().id_salt("dups").show(ui, |ui| {
                    for (gi, g) in groups.iter().enumerate().take(500) {
                        let all_marked = g.iter().all(|p| dv.marked.contains(p));
                        ui.label(RichText::new(format!("{} × {}", fmt_size(size_of(&g[0])), g.len())).color(if all_marked { Color32::from_rgb(0xd1, 0x34, 0x38) } else { pal.accent }).strong());
                        for p in g {
                            ui.horizontal(|ui| {
                                let mut m = dv.marked.contains(p);
                                if ui.checkbox(&mut m, "").changed() {
                                    if m { dv.marked.insert(p.clone()); } else { dv.marked.remove(p); }
                                }
                                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                if ui.link(name).on_hover_text("Mostrar en el explorador").clicked() {
                                    actions.push(Action::Reveal(p.clone()));
                                }
                                ui.label(RichText::new(p.parent().map(|x| x.display().to_string()).unwrap_or_default()).small().color(pal.text_dim));
                                ui.label(RichText::new(fmt_time(mtime(p))).small().color(pal.text_dim));
                            });
                        }
                        if gi + 1 < groups.len() {
                            ui.add_space(6.0);
                        }
                    }
                });
            });
        if open {
            self.dups = Some(dv);
        } else {
            dv.state.cancel.store(true, Ordering::Relaxed);
        }
    }
}
