//! Ejecución de acciones, deshacer y transferencias.

use super::*;
use crate::apps;
use crate::config::ConflictPolicy;
use crate::disks;
use crate::fsmodel::{self};
use crate::online::{self};
use crate::ops::{self, Job, TransferMode, UndoHint};
use crate::tags::{self};
use crate::thumbs::Thumbs;
use crate::tools;
use eframe::egui::{self};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ================================================================ acciones

impl ExploraApp {
    pub(super) fn apply(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::Activate(i) => {
                if self.cfg.dual {
                    self.tab().active = i;
                }
            }
            Action::Navigate(i, p) => {
                let t = &mut self.tabs[self.active_tab];
                if p.is_dir() {
                    t.panes[i].navigate(p);
                } else {
                    self.toast(format!("No existe: {}", p.display()), true);
                }
            }
            Action::NewTab(p) => {
                self.tabs.push(Tab::new(p));
                self.active_tab = self.tabs.len() - 1;
            }
            Action::OpenInOther(p) => {
                let t = self.tab();
                let other = 1 - t.active;
                t.panes[other].navigate(p);
            }
            Action::Open(i, p) => {
                if p.is_dir() {
                    self.tabs[self.active_tab].panes[i].navigate(p);
                } else if ops::is_program(&p) {
                    self.dialog = Some(Dialog::ConfirmRun(p));
                } else if let Err(e) = ops::open_file(&p) {
                    self.toast(format!("No se pudo abrir: {e}"), true);
                }
            }
            Action::OpenEditor(p) => {
                if let Err(e) = ops::open_in_editor(&p) {
                    self.toast(e, true);
                }
            }
            Action::Copy(v) | Action::Cut(v) if v.is_empty() => {}
            Action::Copy(v) => {
                self.set_system_clipboard(ctx, &v, false);
                self.toast(format!("{} elementos copiados", v.len()), false);
                self.clip = Some((v, TransferMode::Copy));
            }
            Action::Cut(v) => {
                self.set_system_clipboard(ctx, &v, true);
                self.toast(format!("{} elementos cortados", v.len()), false);
                self.clip = Some((v, TransferMode::Move));
            }
            Action::Paste(dest) => {
                if let Some((items, mode)) = self.clip.clone() {
                    let items: Vec<PathBuf> = items.into_iter().filter(|p| p.exists()).collect();
                    if items.is_empty() {
                        self.clip = None;
                        return;
                    }
                    if mode == TransferMode::Move {
                        self.clip = None;
                    }
                    self.start_transfer(items, dest, mode);
                }
            }
            Action::Transfer(items, dest, mode) => self.start_transfer(items, dest, mode),
            Action::ToOther(items, mode) => {
                if let Some(dest) = self.other_pane_path() {
                    self.start_transfer(items, dest, mode);
                }
            }
            Action::Trash(v) => {
                if self.cfg.confirm_trash {
                    self.dialog = Some(Dialog::ConfirmDelete {
                        paths: v,
                        forever: false,
                    });
                } else {
                    let n = v.len();
                    let v2 = v.clone();
                    self.jobs.push(
                        Job::spawn(format!("Enviando {n} a la papelera"), move |p, _| {
                            ops::to_trash(v, p)
                        })
                        .with_undo(UndoHint::Trash(v2)),
                    );
                }
            }
            Action::Delete(v) => {
                self.dialog = Some(Dialog::ConfirmDelete {
                    paths: v,
                    forever: true,
                })
            }
            Action::Rename(p) => {
                let text = if online::needs_display_names(&p) {
                    online::real_name(&p)
                } else {
                    p.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                };
                let pane = self.pane();
                if pane.source().iter().any(|e| e.path == p) {
                    pane.select_only_path(&p);
                    pane.renaming = Some((p, text, true));
                } else {
                    self.dialog = Some(Dialog::Rename {
                        path: p,
                        text,
                        first: true,
                        error: String::new(),
                    });
                }
            }
            Action::RenameTo(old, new) => self.rename_to(old, new),
            Action::AnalyzeSpace(p) => {
                if let Some(old) = self.space.take() {
                    old.state.cancel.store(true, Ordering::Relaxed);
                }
                self.space = Some(SpaceView {
                    state: tools::spawn_scan(p, ctx.clone()),
                    trail: vec![],
                    selected: None,
                    hovered: None,
                });
            }
            Action::FindDuplicates(p) => {
                if let Some(old) = self.dups.take() {
                    old.state.cancel.store(true, Ordering::Relaxed);
                }
                let st =
                    tools::spawn_duplicates(p.clone(), self.cfg.show_hidden, 1024, ctx.clone());
                self.dups = Some(DupView {
                    root: p,
                    state: st,
                    marked: Default::default(),
                });
            }
            Action::SetTag(v, t) => {
                for p in &v {
                    self.tags.set(p, t);
                }
            }
            Action::ShowTag(t) => {
                let paths = self.tags.with_tag(t);
                let title = format!("Etiqueta: {}", tags::name(t));
                self.pane().show_results(title, &paths);
            }
            Action::AdminOpen(p) => match ops::admin_open(&p) {
                Ok(_) => self.toast(
                    "Se abrirá una ventana de administrador (pide tu contraseña)",
                    false,
                ),
                Err(e) => self.toast(e, true),
            },
            Action::AdminEdit(p) => {
                if let Err(e) = ops::admin_edit(&p) {
                    self.toast(e, true);
                }
            }
            Action::PlayAudio(p) => {
                if let Some((_, mut c)) = self.audio.take() {
                    let _ = c.kill();
                }
                match ops::play_audio(&p) {
                    Ok(c) => self.audio = Some((p, c)),
                    Err(e) => self.toast(e, true),
                }
            }
            Action::StopAudio => {
                if let Some((_, mut c)) = self.audio.take() {
                    let _ = c.kill();
                }
            }
            Action::Reveal(p) => {
                if let Some(parent) = p.parent() {
                    let pane = self.pane();
                    pane.navigate(parent.to_path_buf());
                    pane.select_only_path(&p);
                }
            }
            Action::MountPartition(dev, label) => {
                if self.connecting.is_none() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.connecting = Some(dev.clone());
                    self.toast(
                        format!("Montando {label}… (puede pedir tu contraseña)"),
                        false,
                    );
                    let pane = self.active_index();
                    std::thread::spawn(move || {
                        let r = disks::mount(&dev);
                        let _ = tx.send((pane, label, r));
                    });
                    self.mount_rx = Some(rx);
                    self.mounts_at = Instant::now() - Duration::from_secs(10);
                }
            }
            Action::Undo => self.do_undo(),
            Action::OpenWith(paths) => {
                // En Windows se usa su propio diálogo «Abrir con»
                if crate::sys::IS_WINDOWS {
                    if let Some(first) = paths.first()
                        && let Err(e) = crate::sys::open_with_dialog(first)
                    {
                        self.toast(e, true);
                    }
                } else if let Some(first) = paths.first() {
                    let mime = apps::mime_of(first);
                    let default = apps::default_app(&mime);
                    self.dialog = Some(Dialog::OpenWith {
                        paths,
                        mime,
                        default: default.clone(),
                        filter: String::new(),
                        remember: false,
                        show_all: false,
                        selected: default,
                    });
                }
            }
            Action::OpenWithApp(id, paths) => {
                let app = self
                    .apps
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|a| a.id == id)
                    .cloned();
                match app {
                    Some(a) => {
                        if let Err(e) = apps::launch(&a, &paths) {
                            self.toast(e, true);
                        }
                    }
                    None => self.toast("No encontré esa aplicación", true),
                }
            }
            Action::Eject(path) => {
                let home = dirs::home_dir().unwrap_or("/".into());
                for t in &mut self.tabs {
                    for p in &mut t.panes {
                        if p.path.starts_with(&path) {
                            p.navigate(home.clone());
                        }
                    }
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.jobs
                    .push(Job::spawn(format!("Expulsando {name}"), move |pr, _| {
                        if let Err(e) = ops::eject(&path) {
                            pr.lock().unwrap().errors.push(e);
                        }
                    }));
                self.mounts_at = Instant::now() - Duration::from_secs(4);
            }
            Action::ConnectServer(uri) => {
                self.dialog = Some(Dialog::Server {
                    uri,
                    user: String::new(),
                    domain: String::new(),
                    pass: String::new(),
                    error: String::new(),
                    first: true,
                });
            }
            Action::ToggleColumn(k) => {
                let c = &mut self.cfg;
                match k {
                    0 => c.col_ext = !c.col_ext,
                    1 => c.col_type = !c.col_type,
                    2 => c.col_size = !c.col_size,
                    3 => c.col_modified = !c.col_modified,
                    4 => c.col_created = !c.col_created,
                    5 => c.col_perms = !c.col_perms,
                    10 => c.folder_sizes = !c.folder_sizes,
                    11 => c.checkboxes = !c.checkboxes,
                    _ => {}
                }
                let sizes = self.cfg.folder_sizes;
                for t in &mut self.tabs {
                    for p in &mut t.panes {
                        p.dirty = true;
                        if k == 10 && sizes {
                            p.sizes_pending = true;
                        }
                    }
                }
                self.cfg_dirty = true;
            }
            Action::Bulk(v) => {
                self.dialog = Some(Dialog::Bulk(BulkRename {
                    paths: v,
                    use_template: false,
                    template: "{nombre}".into(),
                    start: 1,
                    digits: 2,
                    find: String::new(),
                    replace: String::new(),
                    regex: false,
                    prefix: String::new(),
                    suffix: String::new(),
                    case: CaseMode::Igual,
                    change_ext: false,
                    new_ext: String::new(),
                }))
            }
            Action::NewFolder(d) => {
                let name = ops::unique_name(&d, "Nueva carpeta")
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                self.dialog = Some(Dialog::NewItem {
                    dir: d,
                    folder: true,
                    text: name,
                    first: true,
                    error: String::new(),
                });
            }
            Action::NewFile(d) => {
                let name = ops::unique_name(&d, "Nuevo documento.txt")
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                self.dialog = Some(Dialog::NewItem {
                    dir: d,
                    folder: false,
                    text: name,
                    first: true,
                    error: String::new(),
                });
            }
            Action::Terminal(d) => match ops::open_terminal(&d, &self.cfg.custom_terminal) {
                Ok(t) => self.toast(format!("Terminal abierta ({t})"), false),
                Err(e) => self.toast(e, true),
            },
            Action::Props(v) => {
                let entry = if v.len() == 1 {
                    entry_from_path(&v[0])
                } else {
                    None
                };
                let owner = v.first().map(|p| owner_of(p)).unwrap_or_default();
                let totals = Arc::new(Mutex::new(None));
                let cancel = Arc::new(AtomicBool::new(false));
                let needs = v.iter().any(|p| p.is_dir()) || v.len() > 1;
                if needs {
                    let (t2, c2, v2) = (totals.clone(), cancel.clone(), v.clone());
                    let ctx2 = ctx.clone();
                    std::thread::spawn(move || {
                        let mut acc = (0, 0, 0);
                        for p in v2 {
                            if p.is_dir() {
                                let (s, f, d) = dir_size(&p, &c2);
                                acc = (acc.0 + s, acc.1 + f, acc.2 + d + 1);
                            } else if let Ok(m) = std::fs::metadata(&p) {
                                acc = (acc.0 + m.len(), acc.1 + 1, acc.2);
                            }
                        }
                        *t2.lock().unwrap() = Some(acc);
                        ctx2.request_repaint();
                    });
                }
                let exec = entry.as_ref().map(|e| e.mode & 0o111 != 0).unwrap_or(false);
                self.dialog = Some(Dialog::Properties(Props {
                    paths: v,
                    entry,
                    owner,
                    totals,
                    cancel,
                    exec,
                }));
            }
            Action::CopyPath(v) => {
                let s = v
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                ctx.copy_text(s);
                self.toast("Ruta copiada al portapapeles", false);
            }
            Action::Pin(p) => {
                if !self.cfg.favorites.contains(&p) {
                    self.cfg.favorites.push(p);
                    self.cfg_dirty = true;
                }
            }
            Action::Unpin(p) => {
                self.cfg.favorites.retain(|f| f != &p);
                self.cfg_dirty = true;
            }
            Action::Compress(v, zip) => {
                let base = if v.len() == 1 {
                    v[0].file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or("Archivo".into())
                } else {
                    v[0].parent()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or("Archivo".into())
                };
                let base = if v.len() == 1 && v[0].is_file() {
                    fsmodel::split_name(&base, false).0
                } else {
                    base
                };
                self.dialog = Some(Dialog::Compress {
                    items: v,
                    name: base,
                    zip,
                    first: true,
                });
            }
            Action::Extract(p) => {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.jobs
                    .push(Job::spawn(format!("Extrayendo {name}"), move |pr, _| {
                        ops::extract(p, pr)
                    }));
            }
            Action::Restore(v) => {
                let n = v.len();
                self.jobs
                    .push(Job::spawn(format!("Restaurando {n}"), move |p, _| {
                        ops::restore_from_trash(v, p)
                    }));
            }
            Action::EmptyTrash => {
                self.dialog = Some(Dialog::ConfirmDelete {
                    paths: vec![],
                    forever: true,
                })
            }
            Action::Refresh => {
                self.thumbs = Thumbs::new(ctx.clone());
                self.refresh_all();
            }
        }
    }

    pub(super) fn push_undo(&mut self, u: UndoEntry) {
        self.undo.push(u);
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
    }

    pub(super) fn rename_to(&mut self, old: PathBuf, new: String) {
        let current = if online::needs_display_names(&old) {
            online::real_name(&old)
        } else {
            old.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        if new == current {
            return;
        }
        if new.is_empty() || new.contains('/') || new == "." || new == ".." {
            self.toast("Nombre no válido (no puede estar vacío ni tener «/»)", true);
            return;
        }
        let dst = old.with_file_name(&new);
        let only_case =
            dst.to_string_lossy().to_lowercase() == old.to_string_lossy().to_lowercase();
        if dst.exists() && !only_case {
            self.toast(format!("Ya existe «{new}» en esta carpeta"), true);
            return;
        }
        match std::fs::rename(&old, &dst) {
            Ok(_) => {
                self.thumbs.invalidate(&old);
                self.tags.moved(&old, &dst);
                self.push_undo(UndoEntry {
                    label: format!("Cambiar nombre a «{new}»"),
                    op: UndoOp::Renames(vec![(dst.clone(), old)]),
                });
                let p = self.pane();
                p.load();
                p.select_only_path(&dst);
            }
            Err(e) => self.toast(format!("No se pudo renombrar: {e}"), true),
        }
    }

    pub(super) fn do_undo(&mut self) {
        let Some(u) = self.undo.pop() else {
            self.toast("No hay nada que deshacer", false);
            return;
        };
        let label = u.label.clone();
        match u.op {
            UndoOp::Renames(v) => {
                let mut errs = 0;
                for (now, before) in v.iter().rev() {
                    if before.exists()
                        && before.to_string_lossy().to_lowercase()
                            != now.to_string_lossy().to_lowercase()
                    {
                        errs += 1;
                        continue;
                    }
                    if std::fs::rename(now, before).is_err() {
                        errs += 1;
                    }
                }
                self.refresh_all();
                if errs == 0 {
                    self.toast(format!("↩ Deshecho: {label}"), false);
                } else {
                    self.toast(format!("Deshecho a medias ({errs} no se pudieron)"), true);
                }
            }
            UndoOp::Created(v) => {
                let n = v.len();
                self.jobs.push(Job::spawn(
                    format!("Deshaciendo: {label} ({n} a la papelera)"),
                    move |p, _| ops::to_trash(v, p),
                ));
            }
            UndoOp::Moved(v) => {
                let mut pending: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
                let mut errs = 0;
                for (now, before) in v {
                    if before.exists() {
                        errs += 1;
                        continue;
                    }
                    if std::fs::rename(&now, &before).is_err() {
                        // Otro disco: hay que copiar de vuelta
                        if let Some(parent) = before.parent() {
                            pending.entry(parent.to_path_buf()).or_default().push(now);
                        }
                    }
                }
                for (dest, items) in pending {
                    self.jobs
                        .push(Job::spawn(format!("Deshaciendo: {label}"), move |p, c| {
                            ops::transfer(
                                items,
                                dest,
                                TransferMode::Move,
                                ConflictPolicy::Renombrar,
                                p,
                                c,
                            )
                        }));
                }
                self.refresh_all();
                if errs == 0 {
                    self.toast(format!("↩ Deshecho: {label}"), false);
                } else {
                    self.toast(format!("{errs} elementos no se movieron de vuelta porque ya existe algo con ese nombre"), true);
                }
            }
            UndoOp::Trashed(v) => {
                self.jobs
                    .push(Job::spawn(format!("Deshaciendo: {label}"), move |p, _| {
                        ops::restore_by_original(v, p)
                    }));
            }
        }
    }

    pub(super) fn other_pane_path(&mut self) -> Option<PathBuf> {
        if !self.cfg.dual {
            return None;
        }
        let t = self.tab();
        Some(t.panes[1 - t.active].path.clone())
    }

    pub(super) fn set_system_clipboard(&self, ctx: &egui::Context, v: &[PathBuf], cut: bool) {
        // En Windows, el mismo formato del Explorador: así se puede pegar allí y viceversa
        if crate::sys::IS_WINDOWS {
            crate::sys::set_clipboard_files(v, cut);
            return;
        }
        // Mismo formato que Nautilus: así se puede pegar en Archivos/Nemo y viceversa.
        let mut s = format!(
            "x-special/nautilus-clipboard\n{}\n",
            if cut { "cut" } else { "copy" }
        );
        for p in v {
            s.push_str(&crate::sys::file_uri(p));
            s.push('\n');
        }
        ctx.copy_text(s);
    }

    pub(super) fn start_transfer(
        &mut self,
        items: Vec<PathBuf>,
        dest: PathBuf,
        mode: TransferMode,
    ) {
        if items.is_empty() {
            return;
        }
        if items
            .iter()
            .any(|p| dest.starts_with(p) && dest != *p.parent().unwrap_or(Path::new("/")))
        {
            self.toast(
                "No se puede copiar o mover una carpeta dentro de sí misma",
                true,
            );
            return;
        }
        let names = ops::conflicts(&items, &dest);
        if !names.is_empty() && self.cfg.conflict == ConflictPolicy::Preguntar {
            self.dialog = Some(Dialog::Conflict {
                items,
                dest,
                mode,
                names,
            });
            return;
        }
        self.spawn_transfer(items, dest, mode, self.cfg.conflict);
    }

    pub(super) fn spawn_transfer(
        &mut self,
        items: Vec<PathBuf>,
        dest: PathBuf,
        mode: TransferMode,
        policy: ConflictPolicy,
    ) {
        let n = items.len();
        let dn = dest
            .file_name()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or("/".into());
        let verb = if mode == TransferMode::Move {
            "Moviendo"
        } else {
            "Copiando"
        };
        let what = if n == 1 {
            items[0]
                .file_name()
                .map(|x| format!("«{}»", x.to_string_lossy()))
                .unwrap_or_default()
        } else {
            format!("{n} elementos")
        };
        let hint = if mode == TransferMode::Move {
            UndoHint::Move
        } else {
            UndoHint::Copy
        };
        self.jobs.push(
            Job::spawn(format!("{verb} {what} a {dn}"), move |p, c| {
                ops::transfer(items, dest, mode, policy, p, c)
            })
            .with_undo(hint),
        );
    }

    pub(super) fn poll_jobs(&mut self) {
        let mut finished = Vec::new();
        let mut undo_new: Vec<UndoEntry> = Vec::new();
        self.jobs.retain(|j| {
            let g = j.progress.lock().unwrap();
            if g.finished {
                finished.push((
                    j.title.clone(),
                    g.errors.clone(),
                    j.cancel.load(Ordering::Relaxed),
                ));
                let label = j.title.split(" a ").next().unwrap_or(&j.title).to_string();
                let op = match &j.undo {
                    UndoHint::Copy => {
                        let v: Vec<PathBuf> = g
                            .pairs
                            .iter()
                            .filter(|(_, _, new)| *new)
                            .map(|(_, d, _)| d.clone())
                            .collect();
                        (!v.is_empty()).then_some(UndoOp::Created(v))
                    }
                    UndoHint::Move => {
                        for (s, d, _) in &g.pairs {
                            self.tags.moved(s, d);
                        }
                        let v: Vec<(PathBuf, PathBuf)> = g
                            .pairs
                            .iter()
                            .map(|(s, d, _)| (d.clone(), s.clone()))
                            .collect();
                        (!v.is_empty()).then_some(UndoOp::Moved(v))
                    }
                    UndoHint::Trash(items) => {
                        let v: Vec<PathBuf> = items
                            .iter()
                            .filter(|p| std::fs::symlink_metadata(p).is_err())
                            .cloned()
                            .collect();
                        (!v.is_empty()).then_some(UndoOp::Trashed(v))
                    }
                    UndoHint::Created(v) => {
                        let v: Vec<PathBuf> = v.iter().filter(|p| p.exists()).cloned().collect();
                        (!v.is_empty()).then_some(UndoOp::Created(v))
                    }
                    UndoHint::None => None,
                };
                if let Some(op) = op {
                    undo_new.push(UndoEntry { label, op });
                }
                false
            } else {
                true
            }
        });
        for u in undo_new {
            self.push_undo(u);
        }
        for (title, errors, cancelled) in finished {
            if cancelled {
                self.toast(format!("Cancelado: {title}"), true);
            } else if errors.is_empty() {
                let done = title
                    .replacen("Copiando", "Copiado", 1)
                    .replacen("Moviendo", "Movido", 1)
                    .replacen("Enviando", "Enviado", 1)
                    .replacen("Extrayendo", "Extraído", 1)
                    .replacen("Comprimiendo", "Comprimido", 1)
                    .replacen("Eliminando", "Eliminado", 1)
                    .replacen("Restaurando", "Restaurado", 1)
                    .replacen("Vaciando", "Vaciada", 1)
                    .replacen("Renombrando", "Renombrado", 1);
                self.toast(format!("✔ {done}"), false);
            } else {
                let more = if errors.len() > 3 {
                    format!("\n…y {} errores más", errors.len() - 3)
                } else {
                    String::new()
                };
                self.toast(
                    format!(
                        "{title}: {} problema(s)\n{}{more}",
                        errors.len(),
                        errors
                            .iter()
                            .take(3)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                    true,
                );
            }
            self.refresh_all();
        }
    }
}

// ================================================================ diálogos

pub(super) fn apply_case(s: &str, c: CaseMode) -> String {
    match c {
        CaseMode::Igual => s.to_string(),
        CaseMode::Minusculas => s.to_lowercase(),
        CaseMode::Mayusculas => s.to_uppercase(),
        CaseMode::Titulo => s
            .split(' ')
            .map(|w| {
                let mut ch = w.chars();
                match ch.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + &ch.as_str().to_lowercase(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

impl BulkRename {
    /// Calcula los nombres nuevos. Devuelve error de regex si lo hay.
    pub(super) fn preview(&self) -> Result<Vec<String>, String> {
        let re = if self.regex && !self.find.is_empty() {
            Some(regex::Regex::new(&self.find).map_err(|e| format!("Regex inválida: {e}"))?)
        } else {
            None
        };
        let mut out = Vec::new();
        for (n, p) in self.paths.iter().enumerate() {
            let name = p
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            let is_dir = p.is_dir();
            let (stem, ext) = fsmodel::split_name(&name, is_dir);
            let ext_orig = if ext.is_empty() {
                String::new()
            } else {
                name[name.len() - ext.len()..].to_string()
            };
            let mut s = if self.use_template {
                let num = format!("{:0width$}", self.start as usize + n, width = self.digits);
                let date = std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(crate::fsmodel::local_time)
                    .map(|t| t.strftime("%Y-%m-%d").to_string())
                    .unwrap_or_default();
                self.template
                    .replace("{nombre}", &stem)
                    .replace("{n}", &num)
                    .replace("{fecha}", &date)
                    .replace("{ext}", &ext)
            } else {
                stem.clone()
            };
            if !self.find.is_empty() {
                s = match &re {
                    Some(re) => re.replace_all(&s, self.replace.as_str()).to_string(),
                    None => s.replace(&self.find, &self.replace),
                };
            }
            s = format!("{}{}{}", self.prefix, s, self.suffix);
            s = apply_case(&s, self.case);
            let e = if self.change_ext {
                self.new_ext.trim().trim_start_matches('.').to_string()
            } else {
                ext_orig
            };
            out.push(if e.is_empty() { s } else { format!("{s}.{e}") });
        }
        Ok(out)
    }
}
