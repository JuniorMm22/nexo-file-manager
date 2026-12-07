//! Panel de vista previa.

use super::*;
use crate::online::{self};
use crate::ops::{self};
use crate::tags::{self};
use crate::thumbs::{self};
use eframe::egui::{self, Align, Layout, RichText};

// ================================================================ panel de vista previa

impl ExploraApp {
    pub(super) fn ui_preview(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let fill = self.pal.sidebar;
        let ai = self.active_index();
        egui::SidePanel::right("preview")
            .resizable(true)
            .default_width(300.0)
            .width_range(200.0..=600.0)
            .frame(
                egui::Frame::none()
                    .fill(fill)
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                let p = &self.tabs[self.active_tab].panes[ai];
                let dark = self.pal.dark;
                let dim = self.pal.text_dim;
                if p.selected.len() > 1 {
                    let es = p.selected_entries();
                    let size: u64 = es.iter().map(|e| e.size).sum();
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("🗐").size(64.0).color(self.pal.accent));
                        ui.heading(format!("{} elementos seleccionados", es.len()));
                        ui.label(
                            RichText::new(format!("{} en archivos", fmt_size(size))).color(dim),
                        );
                    });
                    ui.add_space(10.0);
                    let mut cats: std::collections::BTreeMap<Category, usize> = Default::default();
                    for e in &es {
                        *cats.entry(e.category).or_default() += 1;
                    }
                    for (c, n) in cats {
                        ui.label(
                            RichText::new(format!("{}  {}: {n}", c.icon(), c.label()))
                                .color(c.color(dark)),
                        );
                    }
                    return;
                }
                let entry = p.focused_entry().cloned();
                let Some(e) = entry else {
                    let title = p.title();
                    let n = p.order.len();
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("📂")
                                .size(64.0)
                                .color(Category::Carpeta.color(dark)),
                        );
                        ui.heading(title);
                        ui.label(RichText::new(format!("{n} elementos")).color(dim));
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Selecciona un archivo para ver su vista previa.")
                                .color(dim),
                        );
                    });
                    return;
                };

                // Datos extra según el tipo: contenido de comprimidos, tablas CSV, Markdown, tamaño de imagen
                if self
                    .preview_extra
                    .as_ref()
                    .map(|(pp, _)| pp != &e.path)
                    .unwrap_or(true)
                {
                    let ex = if e.is_dir || online::is_remote(&e.path) {
                        PreviewExtra::Nothing
                    } else if e.ext == "md" || e.ext == "markdown" {
                        thumbs::text_preview(&e.path)
                            .map(PreviewExtra::Markdown)
                            .unwrap_or(PreviewExtra::Nothing)
                    } else if e.ext == "csv" || e.ext == "tsv" {
                        ops::read_csv(&e.path, 120)
                            .map(PreviewExtra::Table)
                            .unwrap_or(PreviewExtra::Nothing)
                    } else if e.category == Category::Comprimido
                        || matches!(e.ext.as_str(), "jar" | "apk")
                    {
                        ops::list_archive(&e.path, 300)
                            .map(|(v, n)| PreviewExtra::Archive(v, n))
                            .unwrap_or(PreviewExtra::Nothing)
                    } else if e.category == Category::Imagen {
                        image::image_dimensions(&e.path)
                            .map(|(w, h)| PreviewExtra::Image(w, h))
                            .unwrap_or(PreviewExtra::Nothing)
                    } else {
                        PreviewExtra::Nothing
                    };
                    self.preview_extra = Some((e.path.clone(), ex));
                }
                let playing = self
                    .audio
                    .as_ref()
                    .map(|(p, _)| p == &e.path)
                    .unwrap_or(false);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let w = ui.available_width();
                        let mut shown = false;
                        if !e.is_dir && thumbs::can_thumb(&e.ext) {
                            if let Some(tex) = self.thumbs.get(&e.path, 512) {
                                let sz = tex.size_vec2();
                                let scale = (w / sz.x).min(360.0 / sz.y).min(1.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(sz * scale)
                                            .rounding(6.0),
                                    );
                                });
                                shown = true;
                            } else if !self.thumbs.is_failed(&e.path, 512) {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    ui.spinner();
                                    ui.add_space(40.0);
                                });
                                shown = true;
                            }
                        }
                        if !shown {
                            match &self.preview_extra {
                                Some((_, PreviewExtra::Markdown(t))) => {
                                    egui::Frame::none()
                                        .fill(self.pal.content)
                                        .rounding(6.0)
                                        .inner_margin(10.0)
                                        .show(ui, |ui| {
                                            egui::ScrollArea::vertical()
                                                .max_height(420.0)
                                                .id_salt("mdprev")
                                                .show(ui, |ui| {
                                                    egui_commonmark::CommonMarkViewer::new().show(
                                                        ui,
                                                        &mut self.md_cache,
                                                        t,
                                                    );
                                                });
                                        });
                                    shown = true;
                                }
                                Some((_, PreviewExtra::Table(rows))) => {
                                    egui::Frame::none()
                                        .fill(self.pal.content)
                                        .rounding(6.0)
                                        .inner_margin(6.0)
                                        .show(ui, |ui| {
                                            egui::ScrollArea::both()
                                                .max_height(360.0)
                                                .id_salt("csvprev")
                                                .show(ui, |ui| {
                                                    egui::Grid::new("csvgrid")
                                                        .striped(true)
                                                        .spacing([12.0, 3.0])
                                                        .show(ui, |ui| {
                                                            for (ri, row) in rows.iter().enumerate()
                                                            {
                                                                for cell in row {
                                                                    let mut c: String = cell
                                                                        .chars()
                                                                        .take(40)
                                                                        .collect();
                                                                    if cell.chars().count() > 40 {
                                                                        c.push('…');
                                                                    }
                                                                    let t =
                                                                        RichText::new(c).size(12.0);
                                                                    ui.label(if ri == 0 {
                                                                        t.strong()
                                                                    } else {
                                                                        t
                                                                    });
                                                                }
                                                                ui.end_row();
                                                            }
                                                        });
                                                });
                                        });
                                    ui.label(
                                        RichText::new(format!(
                                            "Mostrando las primeras {} filas",
                                            rows.len()
                                        ))
                                        .small()
                                        .color(dim),
                                    );
                                    shown = true;
                                }
                                _ => {}
                            }
                        }
                        let is_texty = !e.is_dir
                            && e.size < 50 * 1024 * 1024
                            && matches!(
                                e.category,
                                Category::Texto
                                    | Category::Codigo
                                    | Category::Hoja
                                    | Category::Otro
                                    | Category::Ejecutable
                            )
                            && e.ext != "xlsx"
                            && e.ext != "xls"
                            && e.ext != "ods";
                        if !shown && is_texty {
                            if self
                                .preview_text
                                .as_ref()
                                .map(|(p, _)| p != &e.path)
                                .unwrap_or(true)
                            {
                                self.preview_text =
                                    Some((e.path.clone(), thumbs::text_preview(&e.path)));
                            }
                            if let Some((_, Some(txt))) = &self.preview_text {
                                egui::Frame::none()
                                    .fill(self.pal.content)
                                    .rounding(6.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        egui::ScrollArea::both()
                                            .max_height(380.0)
                                            .id_salt("txtprev")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(txt.as_str())
                                                            .monospace()
                                                            .size(12.0),
                                                    )
                                                    .extend(),
                                                );
                                            });
                                    });
                                shown = true;
                            }
                        }
                        if !shown {
                            ui.vertical_centered(|ui| {
                                ui.add_space(20.0);
                                ui.label(
                                    RichText::new(e.category.icon())
                                        .size(80.0)
                                        .color(e.category.color(dark)),
                                );
                            });
                        }
                        if e.category == Category::Audio {
                            ui.vertical_centered(|ui| {
                                if playing {
                                    if ui.button(RichText::new("⏹  Detener").size(15.0)).clicked()
                                    {
                                        actions.push(Action::StopAudio);
                                    }
                                    ui.label(
                                        RichText::new("Reproduciendo…").color(self.pal.accent),
                                    );
                                } else if ui
                                    .button(RichText::new("▶  Reproducir").size(15.0))
                                    .clicked()
                                {
                                    actions.push(Action::PlayAudio(e.path.clone()));
                                }
                            });
                        }
                        if let Some((_, PreviewExtra::Archive(items, total))) = &self.preview_extra
                        {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("Contenido ({total} elementos)")).strong(),
                            );
                            egui::Frame::none()
                                .fill(self.pal.content)
                                .rounding(6.0)
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .max_height(240.0)
                                        .id_salt("zipprev")
                                        .show(ui, |ui| {
                                            for (n, sz) in items {
                                                ui.horizontal(|ui| {
                                                    let icon = if n.ends_with('/') {
                                                        "📁"
                                                    } else {
                                                        "📄"
                                                    };
                                                    ui.label(
                                                        RichText::new(format!("{icon} {n}"))
                                                            .size(12.0),
                                                    );
                                                    if !n.ends_with('/') {
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new(fmt_size(*sz))
                                                                        .size(11.0)
                                                                        .color(dim),
                                                                );
                                                            },
                                                        );
                                                    }
                                                });
                                            }
                                            if *total > items.len() {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "…y {} más",
                                                        total - items.len()
                                                    ))
                                                    .small()
                                                    .color(dim),
                                                );
                                            }
                                        });
                                });
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new(&e.name).size(16.0).strong());
                        ui.label(RichText::new(type_description(&e)).color(dim));
                        ui.add_space(8.0);
                        egui::Grid::new("pinfo")
                            .num_columns(2)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                                    ui.label(RichText::new(k).color(dim));
                                    ui.label(v);
                                    ui.end_row();
                                };
                                if !e.is_dir {
                                    row(
                                        ui,
                                        "Tamaño",
                                        format!("{} ({} bytes)", fmt_size(e.size), e.size),
                                    );
                                }
                                if !e.ext.is_empty() {
                                    row(ui, "Extensión", format!(".{}", e.ext));
                                }
                                if let Some((_, PreviewExtra::Image(w, h))) = &self.preview_extra {
                                    row(ui, "Dimensiones", format!("{w} × {h} píxeles"));
                                }
                                if let Some(t) = self.tags.get(&e.path) {
                                    row(ui, "Etiqueta", tags::name(t).to_string());
                                }
                                row(ui, "Modificado", fmt_time(e.modified));
                                row(ui, "Creado", fmt_time(e.created));
                                row(
                                    ui,
                                    "Permisos",
                                    format!(
                                        "{}  ({:o})",
                                        fmt_mode(e.mode, e.is_dir),
                                        e.mode & 0o777
                                    ),
                                );
                                if e.is_symlink {
                                    row(
                                        ui,
                                        "Enlace a",
                                        std::fs::read_link(&e.path)
                                            .map(|t| t.display().to_string())
                                            .unwrap_or_default(),
                                    );
                                }
                                if p.searching_mode {
                                    row(
                                        ui,
                                        "Ubicación",
                                        e.path
                                            .parent()
                                            .map(|x| x.display().to_string())
                                            .unwrap_or_default(),
                                    );
                                }
                            });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(if e.is_dir { "📂 Abrir" } else { "▶ Abrir" })
                                .clicked()
                            {
                                actions.push(Action::Open(ai, e.path.clone()));
                            }
                            if !e.is_dir && ui.button("📝 Editor").clicked() {
                                actions.push(Action::OpenEditor(e.path.clone()));
                            }
                            if ui.button("ℹ Propiedades").clicked() {
                                actions.push(Action::Props(vec![e.path.clone()]));
                            }
                        });
                    });
            });
    }
}
