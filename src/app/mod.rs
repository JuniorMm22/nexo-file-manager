//! Interfaz principal de Nexo (Explorador de archivos).

use crate::apps;
use crate::config::{Config, ThemePref};
use crate::disks;
use crate::fsmodel::*;
use crate::online::{self, Account};
use crate::ops::{Job, TransferMode};
use crate::pane::Pane;
use crate::tags::TagStore;
use crate::term::Terminal;
use crate::theme::{self, Palette, SystemTheme};
use crate::thumbs::Thumbs;
use crate::tools;
use crate::views::{FolderView, ViewStore};
use eframe::egui::{self, Color32};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod acciones;
mod barras;
mod dialogos;
mod herramientas;
mod lateral;
mod paneles;
mod teclado;
mod vista_previa;

// ================================================================ tipos

pub struct Tab {
    pub panes: [Pane; 2],
    pub active: usize,
}

impl Tab {
    fn new(path: PathBuf) -> Self {
        Tab {
            panes: [Pane::new(path.clone()), Pane::new(path)],
            active: 0,
        }
    }
}

#[derive(Clone)]
enum Action {
    Activate(usize),
    Navigate(usize, PathBuf),
    NewTab(PathBuf),
    OpenInOther(PathBuf),
    Open(usize, PathBuf),
    OpenEditor(PathBuf),
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
    Paste(PathBuf),
    Trash(Vec<PathBuf>),
    Delete(Vec<PathBuf>),
    Rename(PathBuf),
    Bulk(Vec<PathBuf>),
    NewFolder(PathBuf),
    NewFile(PathBuf),
    Terminal(PathBuf),
    Props(Vec<PathBuf>),
    CopyPath(Vec<PathBuf>),
    Pin(PathBuf),
    Unpin(PathBuf),
    Compress(Vec<PathBuf>, bool),
    Extract(PathBuf),
    ToOther(Vec<PathBuf>, TransferMode),
    Transfer(Vec<PathBuf>, PathBuf, TransferMode),
    Restore(Vec<PathBuf>),
    EmptyTrash,
    Refresh,
    Undo,
    OpenWith(Vec<PathBuf>),
    OpenWithApp(String, Vec<PathBuf>),
    RenameTo(PathBuf, String),
    Eject(PathBuf),
    ConnectServer(String),
    ToggleColumn(u8),
    AnalyzeSpace(PathBuf),
    FindDuplicates(PathBuf),
    SetTag(Vec<PathBuf>, Option<u8>),
    ShowTag(u8),
    AdminOpen(PathBuf),
    AdminEdit(PathBuf),
    PlayAudio(PathBuf),
    StopAudio,
    Reveal(PathBuf),
    MountPartition(String, String),
}

struct SpaceView {
    state: Arc<tools::ScanState>,
    trail: Vec<usize>,
    selected: Option<usize>,
    hovered: Option<usize>,
}

struct DupView {
    root: PathBuf,
    state: Arc<tools::DupState>,
    marked: std::collections::HashSet<PathBuf>,
}

enum PreviewExtra {
    Archive(Vec<(String, u64)>, usize),
    Table(Vec<Vec<String>>),
    Markdown(String),
    Image(u32, u32),
    Nothing,
}

#[derive(Clone)]
enum UndoOp {
    /// (ruta actual, ruta anterior): se renombra de vuelta
    Renames(Vec<(PathBuf, PathBuf)>),
    /// Archivos creados (copias, carpetas nuevas): se mandan a la papelera
    Created(Vec<PathBuf>),
    /// (ruta actual, ruta anterior): se mueven de vuelta
    Moved(Vec<(PathBuf, PathBuf)>),
    /// Rutas originales de lo enviado a la papelera: se restauran
    Trashed(Vec<PathBuf>),
}

struct UndoEntry {
    label: String,
    op: UndoOp,
}

struct DragState {
    paths: Vec<PathBuf>,
}

struct Toast {
    text: String,
    error: bool,
    at: Instant,
}

#[derive(Clone, Copy, PartialEq)]
enum CaseMode {
    Igual,
    Minusculas,
    Mayusculas,
    Titulo,
}

struct BulkRename {
    paths: Vec<PathBuf>,
    use_template: bool,
    template: String,
    start: u32,
    digits: usize,
    find: String,
    replace: String,
    regex: bool,
    prefix: String,
    suffix: String,
    case: CaseMode,
    change_ext: bool,
    new_ext: String,
}

struct Props {
    paths: Vec<PathBuf>,
    entry: Option<Entry>,
    owner: String,
    totals: Arc<Mutex<Option<(u64, u64, u64)>>>,
    cancel: Arc<AtomicBool>,
    exec: bool,
}

enum Dialog {
    Rename {
        path: PathBuf,
        text: String,
        first: bool,
        error: String,
    },
    NewItem {
        dir: PathBuf,
        folder: bool,
        text: String,
        first: bool,
        error: String,
    },
    Bulk(BulkRename),
    ConfirmDelete {
        paths: Vec<PathBuf>,
        forever: bool,
    },
    /// Confirmar antes de ejecutar un programa (ELF o AppImage)
    ConfirmRun(PathBuf),
    Conflict {
        items: Vec<PathBuf>,
        dest: PathBuf,
        mode: TransferMode,
        names: Vec<String>,
    },
    Properties(Props),
    Compress {
        items: Vec<PathBuf>,
        name: String,
        zip: bool,
        first: bool,
    },
    Settings,
    Shortcuts,
    About,
    OpenWith {
        paths: Vec<PathBuf>,
        mime: String,
        default: Option<String>,
        filter: String,
        remember: bool,
        show_all: bool,
        selected: Option<String>,
    },
    Server {
        uri: String,
        user: String,
        domain: String,
        pass: String,
        error: String,
        first: bool,
    },
}

pub struct ExploraApp {
    cfg: Config,
    cfg_dirty: bool,
    last_save: Instant,
    tabs: Vec<Tab>,
    active_tab: usize,
    clip: Option<(Vec<PathBuf>, TransferMode)>,
    jobs: Vec<Job>,
    dialog: Option<Dialog>,
    toasts: Vec<Toast>,
    drag: Option<DragState>,
    drop_target: Option<PathBuf>,
    thumbs: Thumbs,
    sys_theme: Arc<Mutex<SystemTheme>>,
    applied_theme: Option<(bool, Option<Color32>)>,
    pal: Palette,
    mounts: Vec<(Mount, Option<DiskSpace>)>,
    mounts_at: Instant,
    space_cache: HashMap<PathBuf, (Instant, Option<(u64, u64)>)>,
    preview_text: Option<(PathBuf, Option<String>)>,
    focus_search: Option<usize>,
    focus_address: Option<usize>,
    last_title: String,
    accounts_state: Arc<Mutex<Vec<Account>>>,
    accounts: Vec<Account>,
    mount_rx: Option<std::sync::mpsc::Receiver<(usize, String, Result<PathBuf, String>)>>,
    connecting: Option<String>,
    undo: Vec<UndoEntry>,
    apps: Arc<Mutex<Vec<apps::DesktopApp>>>,
    views: ViewStore,
    tags: TagStore,
    space: Option<SpaceView>,
    dups: Option<DupView>,
    audio: Option<(PathBuf, std::process::Child)>,
    preview_extra: Option<(PathBuf, PreviewExtra)>,
    md_cache: egui_commonmark::CommonMarkCache,
    partitions: Vec<disks::Partition>,
    os_names: HashMap<PathBuf, Option<String>>,
    is_root: bool,
    term: Option<Terminal>,
    term_open: bool,
    term_rect: Option<egui::Rect>,
    about_icon: Option<egui::TextureHandle>,
}

// ================================================================ arranque

impl ExploraApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::load_system_font(&ctx);
        let cfg = Config::load();
        ctx.set_zoom_factor(cfg.ui_scale.clamp(0.7, 2.0));
        let sys_theme = theme::spawn_watcher(ctx.clone());
        let accounts_state = online::spawn_watcher(ctx.clone());

        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let mut tabs: Vec<Tab> = Vec::new();
        if let Some(p) = start {
            let p = if p.is_file() {
                p.parent().map(|x| x.to_path_buf()).unwrap_or(home.clone())
            } else {
                p
            };
            tabs.push(Tab::new(p));
        } else {
            for p in cfg.last_tabs.iter().filter(|p| p.is_dir()).take(12) {
                tabs.push(Tab::new(p.clone()));
            }
        }
        if tabs.is_empty() {
            tabs.push(Tab::new(home));
        }
        let pal = theme::palette(false, None);
        ExploraApp {
            cfg,
            cfg_dirty: false,
            last_save: Instant::now(),
            tabs,
            active_tab: 0,
            clip: None,
            jobs: vec![],
            dialog: None,
            toasts: vec![],
            drag: None,
            drop_target: None,
            thumbs: Thumbs::new(ctx),
            sys_theme,
            applied_theme: None,
            pal,
            mounts: vec![],
            mounts_at: Instant::now() - Duration::from_secs(60),
            space_cache: HashMap::new(),
            preview_text: None,
            focus_search: None,
            focus_address: None,
            last_title: String::new(),
            accounts_state,
            accounts: vec![],
            mount_rx: None,
            connecting: None,
            undo: Vec::new(),
            apps: apps::spawn_loader(),
            views: ViewStore::load(),
            tags: TagStore::load(),
            space: None,
            dups: None,
            audio: None,
            preview_extra: None,
            md_cache: Default::default(),
            partitions: vec![],
            os_names: HashMap::new(),
            is_root: unsafe { libc::getuid() } == 0,
            term: None,
            term_open: false,
            term_rect: None,
            about_icon: None,
        }
    }

    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_tab]
    }

    fn pane(&mut self) -> &mut Pane {
        let t = &mut self.tabs[self.active_tab];
        let i = if self.cfg.dual { t.active } else { 0 };
        &mut t.panes[i]
    }

    fn active_index(&self) -> usize {
        if self.cfg.dual {
            self.tabs[self.active_tab].active
        } else {
            0
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    fn refresh_all(&mut self) {
        for t in &mut self.tabs {
            for p in &mut t.panes {
                if !p.searching_mode {
                    p.load();
                }
            }
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let sys = *self.sys_theme.lock().unwrap();
        let dark = match self.cfg.theme {
            ThemePref::Sistema => sys.dark,
            ThemePref::Claro => false,
            ThemePref::Oscuro => true,
        };
        let want = (dark, sys.accent);
        if self.applied_theme != Some(want) {
            self.pal = theme::palette(dark, sys.accent);
            theme::apply(ctx, &self.pal);
            let dark_changed = self.applied_theme.map(|(d, _)| d != dark).unwrap_or(true);
            self.applied_theme = Some(want);
            if dark_changed {
                self.about_icon = None;
                // El icono también cambia: el de la ventana y el del menú de aplicaciones
                if let Some(ic) = crate::icon::window_icon(dark) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(ic))));
                }
                std::thread::spawn(move || crate::icon::install_user_icon(dark));
            }
        }
    }

    fn free_space(&mut self, path: &Path) -> Option<(u64, u64)> {
        let fresh = self
            .space_cache
            .get(path)
            .map(|(t, _)| t.elapsed().as_secs() < 5)
            .unwrap_or(false);
        if !fresh {
            let v = disk_space(path).map(|d| (d.free, d.total));
            self.space_cache
                .insert(path.to_path_buf(), (Instant::now(), v));
        }
        self.space_cache.get(path).and_then(|x| x.1)
    }
}

// ================================================================ bucle principal

impl eframe::App for ExploraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_theme(ctx);
        self.thumbs.poll();
        self.poll_jobs();
        if self.mounts_at.elapsed().as_secs() >= 5 {
            self.mounts = mounts()
                .into_iter()
                .map(|m| {
                    let s = disk_space(&m.path);
                    (m, s)
                })
                .collect();
            for (m, _) in &self.mounts {
                if m.path != Path::new("/") && !self.os_names.contains_key(&m.path) {
                    self.os_names
                        .insert(m.path.clone(), disks::os_name(&m.path));
                }
            }
            self.partitions = disks::unmounted();
            self.mounts_at = Instant::now();
        }
        self.accounts = self.accounts_state.lock().unwrap().clone();
        self.poll_mount();
        let (hidden, ff, dual) = (self.cfg.show_hidden, self.cfg.folders_first, self.cfg.dual);
        let active_pi = if dual {
            self.tabs[self.active_tab].active
        } else {
            0
        };
        let other_path = if dual {
            Some(self.tabs[self.active_tab].panes[active_pi].path.clone())
        } else {
            None
        };
        for (ti, t) in self.tabs.iter_mut().enumerate() {
            for (pi, p) in t.panes.iter_mut().enumerate() {
                p.poll_search();
                p.poll_loading();
                p.poll_folder_sizes();
                if p.sizes_pending {
                    p.sizes_pending = false;
                    if self.cfg.folder_sizes {
                        p.start_folder_sizes();
                    }
                }
                // Cada carpeta recuerda su vista, orden y agrupación
                if !p.searching_mode {
                    if p.view_applied_for != p.path {
                        let v = self.views.get(&p.path);
                        p.view = v.view();
                        p.sort = v.sort();
                        p.asc = v.asc;
                        p.group = v.group();
                        p.view_applied_for = p.path.clone();
                        p.dirty = true;
                    } else if ti == self.active_tab
                        && (pi == active_pi || (dual && other_path.as_ref() != Some(&p.path)))
                    {
                        // Solo el panel visible guarda (si los dos muestran la misma carpeta, manda el activo)
                        self.views
                            .set(&p.path, FolderView::new(p.view, p.sort, p.asc, p.group));
                    }
                }
                if ti == self.active_tab && (pi == 0 || dual) {
                    p.poll_changes(hidden);
                }
                p.recompute(hidden, ff);
            }
        }

        let mut actions: Vec<Action> = Vec::new();
        if self.dialog.is_none() {
            self.handle_keys(ctx, &mut actions);
            self.handle_external_drop(ctx, &mut actions);
        }
        self.drop_target = None;

        self.ui_tabs(ctx, &mut actions);
        self.ui_toolbar(ctx, &mut actions);
        self.ui_status(ctx, &mut actions);
        self.ui_terminal(ctx);
        self.ui_sidebar(ctx, &mut actions);
        if self.cfg.show_preview {
            self.ui_preview(ctx, &mut actions);
        }
        self.ui_central(ctx, &mut actions);
        self.handle_drag(ctx, &mut actions);
        self.ui_dialogs(ctx, &mut actions);
        self.ui_space(ctx, &mut actions);
        self.ui_dups(ctx, &mut actions);
        self.ui_toasts(ctx);
        if let Some((_, child)) = &mut self.audio
            && let Ok(Some(_)) = child.try_wait()
        {
            self.audio = None;
        }

        for a in actions {
            self.apply(a, ctx);
        }

        // Título de la ventana
        let title = format!(
            "{} — {}",
            self.tabs[self.active_tab].panes[self.active_index()].title(),
            crate::APP_NAME
        );
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        // Guardar sesión y opciones de vez en cuando
        let tabs_now: Vec<PathBuf> = self.tabs.iter().map(|t| t.panes[0].path.clone()).collect();
        if tabs_now != self.cfg.last_tabs {
            self.cfg.last_tabs = tabs_now;
            self.cfg_dirty = true;
        }
        if (self.cfg_dirty || self.views.dirty || self.tags.dirty)
            && self.last_save.elapsed().as_secs() >= 2
        {
            self.views.save();
            self.tags.save();
            self.cfg.save();
            self.cfg_dirty = false;
            self.last_save = Instant::now();
        }

        let busy = !self.jobs.is_empty()
            || self
                .tabs
                .iter()
                .any(|t| t.panes.iter().any(|p| p.search_running()))
            || !self.toasts.is_empty()
            || self.drag.is_some()
            || self.connecting.is_some()
            || self.audio.is_some()
            || self
                .space
                .as_ref()
                .map(|s| !s.state.done.load(Ordering::Relaxed))
                .unwrap_or(false)
            || self
                .dups
                .as_ref()
                .map(|d| d.state.groups.lock().unwrap().is_none())
                .unwrap_or(false)
            || self
                .tabs
                .iter()
                .any(|t| t.panes.iter().any(|p| p.sizes_running()))
            || self
                .tabs
                .iter()
                .any(|t| t.panes.iter().any(|p| p.loading.is_some()));
        ctx.request_repaint_after(Duration::from_millis(if busy { 100 } else { 1500 }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some((_, mut c)) = self.audio.take() {
            let _ = c.kill();
        }
        self.tags.save();
        self.views.save();
        self.cfg.save();
    }
}

// ================================================================ teclado
