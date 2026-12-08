//! Diálogos y avisos.

use super::*;
use crate::apps;
use crate::config::ConflictPolicy;
use crate::fsmodel::{self};
use crate::ops::{self, Job, UndoHint};
use eframe::egui::{self, Align2, Color32, Id, Key, RichText, Rounding, Sense, Stroke, vec2};
use std::path::Path;
use std::sync::atomic::Ordering;

impl ExploraApp {
    pub(super) fn ui_dialogs(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        // Fondo oscurecido que bloquea la ventana de atrás
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("modal_bg"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let r = ui.allocate_response(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r.rect, Rounding::ZERO, Color32::from_black_alpha(90));
            });
        let mut keep = true;
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let win = |title: &str| {
            egui::Window::new(title.to_string())
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        };
        match &mut dialog {
            Dialog::Rename {
                path,
                text,
                first,
                error,
            } => {
                win("Cambiar nombre").show(ctx, |ui| {
                    ui.set_min_width(420.0);
                    ui.label(
                        RichText::new(format!(
                            "En: {}",
                            path.parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default()
                        ))
                        .small()
                        .color(self.pal.text_dim),
                    );
                    let id = Id::new("rename_edit");
                    let r = ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id)
                            .desired_width(f32::INFINITY),
                    );
                    if *first {
                        r.request_focus();
                        let stem_len = fsmodel::split_name(text, path.is_dir()).0.chars().count();
                        if let Some(mut st) = egui::text_edit::TextEditState::load(ctx, id) {
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(stem_len),
                            )));
                            st.store(ctx, id);
                        }
                        *first = false;
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xd1, 0x34, 0x38), error.as_str());
                    }
                    ui.add_space(6.0);
                    let mut go = enter;
                    ui.horizontal(|ui| {
                        if ui.button("  Cambiar nombre  ").clicked() {
                            go = true;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                    if go && keep {
                        let new_name = text.trim();
                        if new_name.is_empty() || new_name.contains('/') {
                            *error = "Nombre no válido (no puede estar vacío ni tener «/»).".into();
                        } else {
                            let dst = path.with_file_name(new_name);
                            if dst == *path {
                                keep = false;
                            } else if dst.exists()
                                && dst.to_string_lossy().to_lowercase()
                                    != path.to_string_lossy().to_lowercase()
                            {
                                *error = "Ya existe un elemento con ese nombre.".into();
                            } else {
                                match std::fs::rename(&path, &dst) {
                                    Ok(_) => {
                                        keep = false;
                                        self.thumbs.invalidate(path);
                                        self.push_undo(UndoEntry {
                                            label: "Cambiar nombre".into(),
                                            op: UndoOp::Renames(vec![(dst.clone(), path.clone())]),
                                        });
                                        let i = self.active_index();
                                        let p = &mut self.tabs[self.active_tab].panes[i];
                                        p.load();
                                        p.select_only_path(&dst);
                                    }
                                    Err(e) => *error = format!("{e}"),
                                }
                            }
                        }
                    }
                });
            }
            Dialog::NewItem {
                dir,
                folder,
                text,
                first,
                error,
            } => {
                win(if *folder {
                    "Nueva carpeta"
                } else {
                    "Nuevo documento"
                })
                .show(ctx, |ui| {
                    ui.set_min_width(380.0);
                    let id = Id::new("newitem_edit");
                    let r = ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id)
                            .desired_width(f32::INFINITY),
                    );
                    if *first {
                        r.request_focus();
                        let n = fsmodel::split_name(text, *folder).0.chars().count();
                        if let Some(mut st) = egui::text_edit::TextEditState::load(ctx, id) {
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(n),
                            )));
                            st.store(ctx, id);
                        }
                        *first = false;
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xd1, 0x34, 0x38), error.as_str());
                    }
                    let mut go = enter;
                    ui.horizontal(|ui| {
                        if ui.button("  Crear  ").clicked() {
                            go = true;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                    if go && keep {
                        let name = text.trim().to_string();
                        let p = dir.join(&name);
                        if name.is_empty() || name.contains('/') {
                            *error = "Nombre no válido.".into();
                        } else if p.exists() {
                            *error = "Ya existe un elemento con ese nombre.".into();
                        } else {
                            let r = if *folder {
                                std::fs::create_dir(&p)
                            } else {
                                std::fs::File::create(&p).map(|_| ())
                            };
                            match r {
                                Ok(_) => {
                                    keep = false;
                                    let label = if *folder {
                                        "Nueva carpeta"
                                    } else {
                                        "Nuevo documento"
                                    };
                                    self.push_undo(UndoEntry {
                                        label: label.into(),
                                        op: UndoOp::Created(vec![p.clone()]),
                                    });
                                    let i = self.active_index();
                                    let pane = &mut self.tabs[self.active_tab].panes[i];
                                    pane.load();
                                    pane.select_only_path(&p);
                                }
                                Err(e) => *error = format!("{e}"),
                            }
                        }
                    }
                });
            }
            Dialog::ConfirmDelete { paths, forever } => {
                let empty_trash = paths.is_empty();
                let to_trash_mode = !empty_trash && !*forever;
                let title = if empty_trash {
                    "Vaciar papelera"
                } else if to_trash_mode {
                    "Enviar a la papelera"
                } else {
                    "Eliminar permanentemente"
                };
                win(title).show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    if empty_trash {
                        ui.label("¿Eliminar para siempre todo lo que hay en la papelera?");
                    } else if paths.len() == 1 {
                        ui.label(format!(
                            "¿Seguro que quieres {} «{}»?",
                            if to_trash_mode {
                                "enviar a la papelera"
                            } else {
                                "eliminar permanentemente"
                            },
                            paths[0]
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        ));
                    } else {
                        ui.label(format!(
                            "¿Seguro que quieres {} estos {} elementos?",
                            if to_trash_mode {
                                "enviar a la papelera"
                            } else {
                                "eliminar permanentemente"
                            },
                            paths.len()
                        ));
                    }
                    if !to_trash_mode {
                        ui.label(
                            RichText::new("Esta acción no se puede deshacer.")
                                .color(Color32::from_rgb(0xd1, 0x34, 0x38)),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let btn = egui::Button::new(
                            RichText::new(if to_trash_mode {
                                "  Enviar  "
                            } else {
                                "  Eliminar  "
                            })
                            .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(0xc4, 0x2b, 0x1c));
                        if ui.add(btn).clicked() || enter {
                            let v = std::mem::take(paths);
                            let n = v.len();
                            if empty_trash {
                                self.jobs.push(Job::spawn("Vaciando la papelera", |p, _| {
                                    ops::empty_trash(p)
                                }));
                            } else if to_trash_mode {
                                let v2 = v.clone();
                                self.jobs.push(
                                    Job::spawn(
                                        format!("Enviando {n} a la papelera"),
                                        move |p, _| ops::to_trash(v, p),
                                    )
                                    .with_undo(UndoHint::Trash(v2)),
                                );
                            } else {
                                self.jobs.push(Job::spawn(
                                    format!("Eliminando {n} elementos"),
                                    move |p, c| ops::delete_forever(v, p, c),
                                ));
                            }
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::ConfirmRun(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let disguised = ops::disguised_program(path);
                win("Ejecutar programa").show(ctx, |ui| {
                    ui.set_min_width(420.0);
                    ui.label(format!("«{name}» es un programa. ¿Quieres ejecutarlo?"));
                    ui.label(
                        RichText::new("Ejecuta solo programas que vengan de fuentes en las que confíes.")
                            .color(self.pal.text_dim),
                    );
                    if disguised {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "⚠ Cuidado: tiene extensión de archivo normal, pero en realidad es un programa. \
                                 Es un truco común de los virus.",
                            )
                            .color(Color32::from_rgb(0xd1, 0x34, 0x38)),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        // Con un programa disfrazado, Enter no lo ejecuta: hay que hacer clic
                        if ui.button("  Ejecutar  ").clicked() || (enter && !disguised) {
                            if let Err(e) = ops::run_program(path) {
                                self.toasts.push(Toast {
                                    text: format!("No se pudo ejecutar: {e}"),
                                    error: true,
                                    at: Instant::now(),
                                });
                            }
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Conflict {
                items,
                dest,
                mode,
                names,
            } => {
                win("Ya existen archivos con ese nombre").show(ctx, |ui| {
                    ui.set_min_width(440.0);
                    ui.label(format!(
                        "{} elemento(s) ya existen en «{}»:",
                        names.len(),
                        dest.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or("/".into())
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for n in names.iter().take(50) {
                                ui.label(RichText::new(format!("• {n}")).color(self.pal.text_dim));
                            }
                        });
                    ui.add_space(8.0);
                    let mut choice = None;
                    if ui
                        .button("🔁  Reemplazar los archivos del destino")
                        .clicked()
                    {
                        choice = Some(ConflictPolicy::Reemplazar);
                    }
                    if ui
                        .button("➕  Conservar ambos (renombrar los nuevos)")
                        .clicked()
                    {
                        choice = Some(ConflictPolicy::Renombrar);
                    }
                    if ui.button("⏭  Omitir esos archivos").clicked() {
                        choice = Some(ConflictPolicy::Omitir);
                    }
                    ui.add_space(4.0);
                    if ui.button("Cancelar").clicked() || esc {
                        keep = false;
                    }
                    if let Some(c) = choice {
                        let (it, d, m) = (std::mem::take(items), dest.clone(), *mode);
                        self.spawn_transfer(it, d, m, c);
                        keep = false;
                    }
                });
            }
            Dialog::Compress {
                items,
                name,
                zip,
                first,
            } => {
                win("Comprimir").show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    ui.horizontal(|ui| {
                        ui.radio_value(zip, true, ".zip (compatible con Windows)");
                        ui.radio_value(zip, false, ".tar.gz");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Nombre:");
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(260.0));
                        if *first {
                            r.request_focus();
                            *first = false;
                        }
                        ui.label(if *zip { ".zip" } else { ".tar.gz" });
                    });
                    let mut go = enter;
                    ui.horizontal(|ui| {
                        if ui.button("  Comprimir  ").clicked() {
                            go = true;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                    if go && keep && !name.trim().is_empty() {
                        let dir = items[0].parent().unwrap_or(Path::new("/")).to_path_buf();
                        let file =
                            format!("{}.{}", name.trim(), if *zip { "zip" } else { "tar.gz" });
                        let out = ops::unique_name(&dir, &file);
                        let v = std::mem::take(items);
                        let z = *zip;
                        let out2 = out.clone();
                        self.jobs.push(
                            Job::spawn(format!("Comprimiendo en {file}"), move |p, c| {
                                if z {
                                    ops::compress_zip(v, out, p, c)
                                } else {
                                    ops::compress_tar(v, out, p)
                                }
                            })
                            .with_undo(UndoHint::Created(vec![out2])),
                        );
                        keep = false;
                    }
                });
            }
            Dialog::Bulk(b) => {
                let pal_dim = self.pal.text_dim;
                let mut apply_now = false;
                egui::Window::new("Renombrado masivo")
                    .collapsible(false)
                    .resizable(true)
                    .order(egui::Order::Foreground)
                    .default_size([720.0, 520.0])
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label(RichText::new(format!("{} elementos", b.paths.len())).color(pal_dim));
                        egui::Grid::new("bulkgrid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                            ui.checkbox(&mut b.use_template, "Usar plantilla");
                            ui.horizontal(|ui| {
                                ui.add_enabled(b.use_template, egui::TextEdit::singleline(&mut b.template).desired_width(220.0));
                                ui.add_enabled(b.use_template, egui::DragValue::new(&mut b.start).prefix("desde "));
                                ui.add_enabled(b.use_template, egui::DragValue::new(&mut b.digits).range(1..=6).prefix("dígitos "));
                            });
                            ui.end_row();
                            ui.label("");
                            ui.label(RichText::new("Variables: {nombre}  {n}  {fecha}  {ext}    Ej.: Vacaciones_{n}").small().color(pal_dim));
                            ui.end_row();
                            ui.label("Buscar");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut b.find).desired_width(180.0));
                                ui.label("Reemplazar por");
                                ui.add(egui::TextEdit::singleline(&mut b.replace).desired_width(180.0));
                                ui.checkbox(&mut b.regex, "Regex");
                            });
                            ui.end_row();
                            ui.label("Prefijo / sufijo");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut b.prefix).desired_width(140.0).hint_text("antes"));
                                ui.add(egui::TextEdit::singleline(&mut b.suffix).desired_width(140.0).hint_text("después"));
                            });
                            ui.end_row();
                            ui.label("Mayúsculas");
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut b.case, CaseMode::Igual, "Igual");
                                ui.radio_value(&mut b.case, CaseMode::Minusculas, "minúsculas");
                                ui.radio_value(&mut b.case, CaseMode::Mayusculas, "MAYÚSCULAS");
                                ui.radio_value(&mut b.case, CaseMode::Titulo, "Tipo Título");
                            });
                            ui.end_row();
                            ui.checkbox(&mut b.change_ext, "Cambiar extensión");
                            ui.add_enabled(b.change_ext, egui::TextEdit::singleline(&mut b.new_ext).desired_width(100.0).hint_text("jpg"));
                            ui.end_row();
                        });
                        ui.separator();
                        let preview = b.preview();
                        match &preview {
                            Err(e) => {
                                ui.colored_label(Color32::from_rgb(0xd1, 0x34, 0x38), e);
                            }
                            Ok(names) => {
                                let mut seen = std::collections::HashSet::new();
                                let mut problems = 0;
                                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                    egui::Grid::new("bulkprev").striped(true).num_columns(3).show(ui, |ui| {
                                        ui.label(RichText::new("Nombre actual").strong());
                                        ui.label("");
                                        ui.label(RichText::new("Nombre nuevo").strong());
                                        ui.end_row();
                                        for (p, n) in b.paths.iter().zip(names) {
                                            let old = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                                            let dst = p.with_file_name(n);
                                            let clash = !seen.insert(n.clone()) || (dst.exists() && !b.paths.contains(&dst)) || n.contains('/') || n.trim().is_empty();
                                            if clash {
                                                problems += 1;
                                            }
                                            ui.label(old.clone());
                                            ui.label("→");
                                            let c = if clash { Color32::from_rgb(0xd1, 0x34, 0x38) } else if *n != old { self.pal.accent } else { pal_dim };
                                            ui.label(RichText::new(n).color(c));
                                            ui.end_row();
                                        }
                                    });
                                });
                                if problems > 0 {
                                    ui.colored_label(Color32::from_rgb(0xd1, 0x34, 0x38), format!("{problems} nombre(s) repetidos, inválidos o que ya existen."));
                                }
                                ui.horizontal(|ui| {
                                    if ui.add_enabled(problems == 0, egui::Button::new("  Renombrar todo  ")).clicked() {
                                        apply_now = true;
                                    }
                                    if ui.button("Cancelar").clicked() || esc {
                                        keep = false;
                                    }
                                });
                            }
                        }
                    });
                if apply_now && let Ok(names) = b.preview() {
                    // Dos pasos (nombres temporales) para que A→B y B→A no choquen
                    let mut errors = 0;
                    let mut temps = Vec::new();
                    for (i, p) in b.paths.iter().enumerate() {
                        let tmp = p.with_file_name(format!(".nexo-tmp-{}-{i}", std::process::id()));
                        if std::fs::rename(p, &tmp).is_ok() {
                            temps.push((tmp, p.with_file_name(&names[i]), p.clone()));
                        } else {
                            errors += 1;
                        }
                    }
                    let mut new_paths = Vec::new();
                    let mut undo_pairs = Vec::new();
                    for (tmp, dst, orig) in temps {
                        if std::fs::rename(&tmp, &dst).is_ok() {
                            undo_pairs.push((dst.clone(), orig.clone()));
                            new_paths.push(dst);
                        } else {
                            let _ = std::fs::rename(&tmp, &orig);
                            errors += 1;
                        }
                    }
                    let ok = new_paths.len();
                    if !undo_pairs.is_empty() {
                        self.push_undo(UndoEntry {
                            label: format!("Renombrar {ok} elementos"),
                            op: UndoOp::Renames(undo_pairs),
                        });
                    }
                    self.refresh_all();
                    let i = self.active_index();
                    self.tabs[self.active_tab].panes[i].select_paths(&new_paths);
                    if errors == 0 {
                        self.toast(format!("✔ {ok} elementos renombrados"), false);
                    } else {
                        self.toast(format!("{ok} renombrados, {errors} con error"), true);
                    }
                    keep = false;
                }
            }
            Dialog::Properties(pr) => {
                let dim = self.pal.text_dim;
                let dark = self.pal.dark;
                win("Propiedades").show(ctx, |ui| {
                    ui.set_min_width(420.0);
                    let totals = *pr.totals.lock().unwrap();
                    if let Some(e) = &pr.entry {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(e.category.icon())
                                    .size(40.0)
                                    .color(e.category.color(dark)),
                            );
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&e.name).size(17.0).strong());
                                ui.label(RichText::new(type_description(e)).color(dim));
                            });
                        });
                        ui.separator();
                        egui::Grid::new("props")
                            .num_columns(2)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                let mut row = |k: &str, v: String| {
                                    ui.label(RichText::new(k).color(dim));
                                    ui.label(v);
                                    ui.end_row();
                                };
                                row(
                                    "Ubicación",
                                    e.path
                                        .parent()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_default(),
                                );
                                if e.is_dir {
                                    match totals {
                                        Some((s, f, d)) => {
                                            row("Tamaño", format!("{} ({} bytes)", fmt_size(s), s));
                                            row("Contiene", format!("{f} archivos, {d} carpetas"));
                                        }
                                        None => row("Tamaño", "Calculando…".into()),
                                    }
                                } else {
                                    row(
                                        "Tamaño",
                                        format!("{} ({} bytes)", fmt_size(e.size), e.size),
                                    );
                                }
                                row("Creado", fmt_time(e.created));
                                row("Modificado", fmt_time(e.modified));
                                row(
                                    "Permisos",
                                    format!(
                                        "{}  ({:o})",
                                        fmt_mode(e.mode, e.is_dir),
                                        e.mode & 0o7777
                                    ),
                                );
                                row("Propietario", pr.owner.clone());
                                if let Some(sp) = disk_space(&e.path) {
                                    row(
                                        "Disco",
                                        format!(
                                            "{} libres de {}",
                                            fmt_size(sp.free),
                                            fmt_size(sp.total)
                                        ),
                                    );
                                }
                            });
                        // Windows no tiene permiso de ejecución: lo decide la extensión (.exe)
                        if !e.is_dir && !crate::sys::IS_WINDOWS {
                            ui.separator();
                            if ui
                                .checkbox(
                                    &mut pr.exec,
                                    "Permitir ejecutar como programa (chmod +x)",
                                )
                                .changed()
                                && let Err(err) = ops::set_executable(&e.path, pr.exec)
                            {
                                pr.exec = !pr.exec;
                                ui.colored_label(Color32::RED, format!("{err}"));
                            }
                        }
                    } else {
                        ui.label(
                            RichText::new(format!("{} elementos", pr.paths.len()))
                                .size(17.0)
                                .strong(),
                        );
                        match totals {
                            Some((s, f, d)) => {
                                ui.label(format!("Tamaño total: {} ({} bytes)", fmt_size(s), s));
                                ui.label(format!("{f} archivos, {d} carpetas"));
                            }
                            None => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label("Calculando…");
                                });
                            }
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("  Cerrar  ").clicked() || esc || enter {
                        pr.cancel.store(true, Ordering::Relaxed);
                        keep = false;
                    }
                });
            }
            Dialog::OpenWith {
                paths,
                mime,
                default,
                filter,
                remember,
                show_all,
                selected,
            } => {
                let all_apps = self.apps.lock().unwrap().clone();
                let dim = self.pal.text_dim;
                let accent = self.pal.accent;
                let mut launch: Option<apps::DesktopApp> = None;
                egui::Window::new("Abrir con")
                    .collapsible(false)
                    .resizable(true)
                    .order(egui::Order::Foreground)
                    .default_size([440.0, 480.0])
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        let name = paths[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let what = if paths.len() > 1 { format!("{} archivos", paths.len()) } else { name.clone() };
                        ui.label(RichText::new(what).strong());
                        ui.label(RichText::new(format!("Tipo: {mime}")).small().color(dim));
                        ui.add_space(4.0);
                        ui.add(egui::TextEdit::singleline(filter).hint_text("🔍 Buscar aplicación").desired_width(f32::INFINITY));
                        ui.checkbox(show_all, "Mostrar todas las aplicaciones");
                        let q = filter.to_lowercase();
                        let mut list: Vec<&apps::DesktopApp> = all_apps
                            .iter()
                            .filter(|a| (*show_all || !q.is_empty() || apps::handles(a, mime)) && (q.is_empty() || a.name.to_lowercase().contains(&q)))
                            .collect();
                        list.sort_by_key(|a| (Some(&a.id) != default.as_ref(), !apps::handles(a, mime), a.name.to_lowercase()));
                        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                            if list.is_empty() {
                                ui.label(RichText::new(if all_apps.is_empty() { "Cargando aplicaciones…" } else { "Ninguna aplicación declara este tipo. Marca «Mostrar todas»." }).color(dim));
                            }
                            for a in list {
                                let is_sel = selected.as_deref() == Some(a.id.as_str());
                                let mut t = RichText::new(&a.name);
                                if Some(&a.id) == default.as_ref() {
                                    t = RichText::new(format!("{}   (predeterminada)", a.name)).color(accent);
                                }
                                let r = ui.add_sized([ui.available_width(), 26.0], egui::SelectableLabel::new(is_sel, t));
                                if r.clicked() {
                                    *selected = Some(a.id.clone());
                                }
                                if r.double_clicked() {
                                    launch = Some(a.clone());
                                }
                            }
                        });
                        ui.separator();
                        let ext = paths[0].extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_else(|| mime.clone());
                        ui.checkbox(remember, format!("Usar siempre esta aplicación para {ext}"));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(selected.is_some(), egui::Button::new("  Abrir  ")).clicked() || (enter && selected.is_some()) {
                                launch = all_apps.iter().find(|a| Some(&a.id) == selected.as_ref()).cloned();
                            }
                            if ui.button("Cancelar").clicked() || esc {
                                keep = false;
                            }
                        });
                    });
                if let Some(a) = launch {
                    if *remember {
                        match apps::set_default(&a, mime) {
                            Ok(_) => self.toast(
                                format!("{} es ahora la aplicación predeterminada", a.name),
                                false,
                            ),
                            Err(e) => self
                                .toast(format!("No se pudo guardar la predeterminada: {e}"), true),
                        }
                    }
                    if let Err(e) = apps::launch(&a, paths) {
                        self.toast(e, true);
                    }
                    keep = false;
                }
            }
            Dialog::Server {
                uri,
                user,
                domain,
                pass,
                error,
                first,
            } => {
                let dim = self.pal.text_dim;
                let mut go = false;
                win("Conectar a un servidor").show(ctx, |ui| {
                    ui.set_min_width(460.0);
                    egui::Grid::new("server").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Dirección");
                        let r = ui.add(egui::TextEdit::singleline(uri).hint_text("smb://192.168.1.10/Compartida").desired_width(300.0));
                        if *first {
                            r.request_focus();
                            *first = false;
                        }
                        ui.end_row();
                        ui.label("Usuario");
                        ui.add(egui::TextEdit::singleline(user).hint_text("opcional").desired_width(300.0));
                        ui.end_row();
                        if uri.starts_with("smb://") {
                            ui.label("Dominio");
                            ui.add(egui::TextEdit::singleline(domain).hint_text("WORKGROUP").desired_width(300.0));
                            ui.end_row();
                        }
                        ui.label("Contraseña");
                        ui.add(egui::TextEdit::singleline(pass).password(true).hint_text("opcional").desired_width(300.0));
                        ui.end_row();
                    });
                    if crate::sys::IS_WINDOWS {
                        ui.label(RichText::new("Carpetas compartidas de otro equipo: smb://pc/carpeta  ·  también puedes escribir \\\\pc\\carpeta en la barra de direcciones").small().color(dim));
                    } else {
                        ui.label(RichText::new("Ejemplos: smb://pc/carpeta (Windows)  ·  sftp://usuario@servidor  ·  ftp://servidor  ·  davs://nube.com/remote.php/dav").small().color(dim));
                        ui.label(RichText::new("Para sftp a un servidor nuevo, conéctate una vez con ssh para aceptar su llave.").small().color(dim));
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xd1, 0x34, 0x38), error.as_str());
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("  Conectar  ").clicked() || enter {
                            go = true;
                        }
                        if ui.button("Cancelar").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if go {
                    let u = uri.trim().to_string();
                    if !u.contains("://") {
                        *error = "Escribe la dirección completa, por ejemplo smb://192.168.1.10/Compartida".into();
                    } else if self.connecting.is_some() {
                        *error = "Ya hay una conexión en curso".into();
                    } else {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (us, dm, pw) = (user.clone(), domain.clone(), pass.clone());
                        let pane = self.active_index();
                        let label = u.clone();
                        self.connecting = Some(u.clone());
                        std::thread::spawn(move || {
                            let r = ops::mount_server(&u, &us, &dm, &pw);
                            let _ = tx.send((pane, label, r));
                        });
                        self.mount_rx = Some(rx);
                        self.toast(format!("Conectando con {}…", uri.trim()), false);
                        keep = false;
                    }
                }
            }
            Dialog::Settings => {
                let mut changed = false;
                win("Opciones").show(ctx, |ui| {
                    ui.set_min_width(460.0);
                    egui::Grid::new("settings")
                        .num_columns(2)
                        .spacing([14.0, 10.0])
                        .show(ui, |ui| {
                            ui.label("Terminal");
                            ui.vertical(|ui| {
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut self.cfg.custom_terminal)
                                            .hint_text("Automático (ptyxis, gnome-terminal…)")
                                            .desired_width(260.0),
                                    )
                                    .changed();
                                ui.label(
                                    RichText::new("Déjalo vacío para detectarla sola.")
                                        .small()
                                        .color(self.pal.text_dim),
                                );
                            });
                            ui.end_row();
                            ui.label("Si ya existe al pegar");
                            egui::ComboBox::from_id_salt("conflict")
                                .selected_text(format!("{:?}", self.cfg.conflict))
                                .show_ui(ui, |ui| {
                                    for c in [
                                        ConflictPolicy::Preguntar,
                                        ConflictPolicy::Renombrar,
                                        ConflictPolicy::Reemplazar,
                                        ConflictPolicy::Omitir,
                                    ] {
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.cfg.conflict,
                                                c,
                                                format!("{c:?}"),
                                            )
                                            .changed();
                                    }
                                });
                            ui.end_row();
                            ui.label("Papelera");
                            changed |= ui
                                .checkbox(
                                    &mut self.cfg.confirm_trash,
                                    "Pedir confirmación antes de enviar",
                                )
                                .changed();
                            ui.end_row();
                            ui.label("Tamaño de la interfaz");
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.cfg.ui_scale, 0.8..=1.6)
                                        .step_by(0.05),
                                )
                                .changed()
                            {
                                ctx.set_zoom_factor(self.cfg.ui_scale);
                                changed = true;
                            }
                            ui.end_row();
                        });
                    ui.add_space(6.0);
                    if ui.button("  Cerrar  ").clicked() || esc {
                        keep = false;
                    }
                });
                if changed {
                    self.cfg_dirty = true;
                }
            }
            Dialog::About => {
                let dark = self.pal.dark;
                let tex = self
                    .about_icon
                    .get_or_insert_with(|| {
                        let px = crate::icon::render_rgba(dark, 160)
                            .unwrap_or_else(|| vec![0; 160 * 160 * 4]);
                        ctx.load_texture(
                            "icono_app",
                            egui::ColorImage::from_rgba_unmultiplied([160, 160], &px),
                            egui::TextureOptions::LINEAR,
                        )
                    })
                    .clone();
                win("Acerca de").show(ctx, |ui| {
                    ui.set_min_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(112.0, 112.0)));
                        ui.heading(crate::APP_NAME);
                        ui.label(
                            RichText::new(format!("Versión {}", env!("CARGO_PKG_VERSION")))
                                .color(self.pal.text_dim),
                        );
                        ui.add_space(6.0);
                        ui.label("Gestor de archivos para Fedora y Zorin OS, hecho en Rust.");
                        ui.label(
                            RichText::new("Nexo · Software libre (GPL-3.0)")
                                .color(self.pal.text_dim),
                        );
                        ui.hyperlink_to("github.com/JuniorMm22/nexo-file-manager", crate::REPO_URL);
                        ui.add_space(8.0);
                        if ui.button("  Cerrar  ").clicked() || esc || enter {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Shortcuts => {
                win("Atajos de teclado").show(ctx, |ui| {
                    egui::Grid::new("keys")
                        .num_columns(2)
                        .striped(true)
                        .spacing([24.0, 4.0])
                        .show(ui, |ui| {
                            for (k, d) in [
                                ("Ctrl+C / Ctrl+X / Ctrl+V", "Copiar / cortar / pegar"),
                                ("Ctrl+Z", "Deshacer (mover, copiar, renombrar, papelera…)"),
                                ("Supr", "Enviar a la papelera"),
                                ("Mayús+Supr", "Eliminar permanentemente"),
                                ("F2", "Renombrar en la misma fila (masivo si hay varios)"),
                                ("Ctrl+Mayús+N", "Nueva carpeta"),
                                ("Ctrl+A / Ctrl+I", "Seleccionar todo / invertir"),
                                ("Ctrl+clic / Mayús+clic", "Selección múltiple / rango"),
                                ("Enter", "Abrir"),
                                ("Alt+Enter", "Propiedades"),
                                ("Retroceso / Alt+↑", "Subir un nivel"),
                                ("Alt+← / Alt+→", "Atrás / adelante"),
                                ("Ctrl+L", "Escribir ruta"),
                                ("Ctrl+F", "Buscar (Enter = en subcarpetas)"),
                                ("Ctrl+T / Ctrl+W", "Nueva pestaña / cerrar pestaña"),
                                ("Ctrl+Tab", "Siguiente pestaña"),
                                ("F3", "Panel doble"),
                                ("Tab", "Cambiar de panel (en panel doble)"),
                                ("F4", "Abrir terminal aquí"),
                                ("F12", "Terminal integrada (mostrar / ocultar)"),
                                ("F5", "Actualizar"),
                                ("Ctrl+H", "Mostrar/ocultar ocultos"),
                                ("Ctrl+1 / Ctrl+2", "Vista detalles / iconos"),
                                ("Escribir letras", "Saltar al archivo que empieza así"),
                                ("Arrastrar", "Mover (Ctrl = copiar)"),
                                ("Arrastrar en vacío", "Seleccionar con rectángulo"),
                                ("Clic derecho en columnas", "Elegir columnas"),
                            ] {
                                ui.label(RichText::new(k).monospace());
                                ui.label(d);
                                ui.end_row();
                            }
                        });
                    ui.add_space(6.0);
                    if ui.button("  Cerrar  ").clicked() || esc || enter {
                        keep = false;
                    }
                });
            }
        }
        let _ = actions;
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    pub(super) fn ui_toasts(&mut self, ctx: &egui::Context) {
        self.toasts
            .retain(|t| t.at.elapsed().as_secs_f32() < if t.error { 7.0 } else { 3.0 });
        if self.toasts.is_empty() {
            return;
        }
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, [-16.0, -40.0])
            .show(ctx, |ui| {
                ui.set_max_width((screen.width() * 0.4).max(280.0));
                for t in self.toasts.iter().rev().take(4) {
                    let stroke = if t.error {
                        Color32::from_rgb(0xd1, 0x34, 0x38)
                    } else {
                        self.pal.accent
                    };
                    egui::Frame::popup(ui.style())
                        .stroke(Stroke::new(1.0_f32, stroke))
                        .show(ui, |ui| {
                            ui.label(&t.text);
                        });
                    ui.add_space(4.0);
                }
            });
    }
}
