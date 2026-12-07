//! Estado de un panel: carpeta actual, historial, selección, orden, grupos y filtros.

use crate::fsmodel::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Detalles,
    Iconos,
}

pub enum Row {
    Header {
        key: String,
        label: String,
        count: usize,
        size: u64,
        collapsed: bool,
        items: Vec<usize>,
    },
    Item(usize),
}

pub struct SearchJob {
    pub rx: Receiver<Vec<Entry>>,
    pub cancel: Arc<AtomicBool>,
    pub done: Arc<AtomicBool>,
    pub query: String,
}

pub struct Pane {
    pub path: PathBuf,
    pub back: Vec<PathBuf>,
    pub fwd: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    pub error: Option<String>,

    pub selected: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,

    pub sort: SortKey,
    pub asc: bool,
    pub group: GroupBy,
    pub collapsed: HashSet<String>,
    pub view: ViewMode,

    pub filter: String,
    pub cat_filter: Option<Category>,
    pub ext_filter: Option<String>,
    pub search: Option<SearchJob>,
    pub results: Vec<Entry>,
    pub searching_mode: bool,

    pub editing_address: bool,
    pub address_text: String,

    pub rows: Vec<Row>,
    /// Índices de `source()` en el orden visible (sin grupos colapsados).
    pub order: Vec<usize>,
    pub dirty: bool,
    pub scroll_to_row: Option<usize>,
    pub pending_select: Option<PathBuf>,
    pub grid_cols: usize,
    pub table_width: f32,

    pub loading: Option<Receiver<Result<Vec<Entry>, String>>>,
    /// Renombrado en la misma fila: (archivo, texto, primer cuadro)
    pub renaming: Option<(PathBuf, String, bool)>,
    /// Carpeta a la que ya se le aplicó su vista guardada
    pub view_applied_for: PathBuf,
    /// Tamaños de carpetas calculándose en segundo plano
    sizes_rx: Option<(Receiver<(PathBuf, u64)>, Arc<AtomicBool>)>,
    pub sized: std::collections::HashSet<PathBuf>,
    /// Selección con rectángulo: (punto inicial, selección previa)
    pub band: Option<(eframe::egui::Pos2, HashSet<PathBuf>)>,
    pub sizes_pending: bool,
    /// Título de una lista especial (p. ej. «Etiqueta: Rojo») en lugar de una búsqueda
    pub results_title: Option<String>,
    pub mime_cache: Option<(PathBuf, String, Option<String>)>,
    dir_mtime: Option<SystemTime>,
    last_poll: Instant,
    last_hidden: bool,
}

fn error_text(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "No tienes permiso para ver esta carpeta.".into(),
        std::io::ErrorKind::NotFound => "La carpeta ya no existe.".into(),
        _ => format!("No se pudo abrir: {e}"),
    }
}

impl Pane {
    pub fn new(path: PathBuf) -> Self {
        let mut p = Pane {
            path: path.clone(),
            back: vec![],
            fwd: vec![],
            entries: vec![],
            error: None,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            sort: SortKey::Nombre,
            asc: true,
            group: GroupBy::Ninguno,
            collapsed: HashSet::new(),
            view: ViewMode::Detalles,
            filter: String::new(),
            cat_filter: None,
            ext_filter: None,
            search: None,
            results: vec![],
            searching_mode: false,
            editing_address: false,
            address_text: String::new(),
            rows: vec![],
            order: vec![],
            dirty: true,
            scroll_to_row: None,
            pending_select: None,
            grid_cols: 1,
            table_width: 0.0,
            loading: None,
            renaming: None,
            view_applied_for: PathBuf::new(),
            sizes_rx: None,
            sized: Default::default(),
            band: None,
            sizes_pending: false,
            results_title: None,
            mime_cache: None,
            dir_mtime: None,
            last_poll: Instant::now(),
            last_hidden: false,
        };
        p.load();
        p
    }

    pub fn title(&self) -> String {
        if let (true, Some(t)) = (self.searching_mode, &self.results_title) {
            return t.clone();
        }
        if self.searching_mode {
            return format!("Búsqueda: {}", self.filter);
        }
        if Some(&self.path) == dirs::home_dir().as_ref() {
            return "Carpeta personal".into();
        }
        if Some(self.path.clone()) == trash_files_dir() {
            return "Papelera".into();
        }
        if let Some(n) = crate::online::cached_name(&self.path) {
            return n;
        }
        if self.path.parent() == Some(crate::online::gvfs_root().as_path())
            && let Some((l, _)) = crate::online::friendly_root(&self.path, &[])
        {
            return l
                .trim_start_matches(|c: char| !c.is_alphanumeric())
                .to_string();
        }
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.to_string_lossy().to_string())
    }

    pub fn source(&self) -> &Vec<Entry> {
        if self.searching_mode {
            &self.results
        } else {
            &self.entries
        }
    }

    pub fn is_trash(&self) -> bool {
        Some(self.path.clone()) == trash_files_dir()
    }

    pub fn load(&mut self) {
        // Las carpetas en la nube se leen en segundo plano para no congelar la ventana
        if crate::online::is_remote(&self.path) {
            let (tx, rx) = channel();
            let p = self.path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(read_dir(&p).map_err(|e| error_text(&e)));
            });
            self.loading = Some(rx);
            self.error = None;
            self.dir_mtime = dir_mtime(&self.path);
            self.dirty = true;
            return;
        }
        self.loading = None;
        let r = read_dir(&self.path).map_err(|e| error_text(&e));
        self.apply_loaded(r);
    }

    /// Calcula en segundo plano el tamaño de cada subcarpeta (solo carpetas locales).
    pub fn start_folder_sizes(&mut self) {
        if let Some((_, c)) = self.sizes_rx.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.sized.clear();
        if crate::online::is_remote(&self.path) || self.searching_mode {
            return;
        }
        let dirs: Vec<PathBuf> = self
            .entries
            .iter()
            .filter(|e| e.is_dir && !e.is_symlink)
            .map(|e| e.path.clone())
            .collect();
        if dirs.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        std::thread::spawn(move || {
            for d in dirs {
                if c2.load(Ordering::Relaxed) {
                    break;
                }
                let (s, _, _) = dir_size(&d, &c2);
                if tx.send((d, s)).is_err() {
                    break;
                }
            }
        });
        self.sizes_rx = Some((rx, cancel));
    }

    pub fn poll_folder_sizes(&mut self) {
        let Some((rx, _)) = &self.sizes_rx else {
            return;
        };
        let mut got = false;
        while let Ok((p, s)) = rx.try_recv() {
            if let Some(e) = self.entries.iter_mut().find(|e| e.path == p) {
                e.size = s;
                self.sized.insert(p);
                got = true;
            }
        }
        if got && matches!(self.sort, SortKey::Tamano) || got && self.group == GroupBy::Tamano {
            self.dirty = true;
        }
    }

    pub fn sizes_running(&self) -> bool {
        self.sizes_rx.is_some()
            && self
                .entries
                .iter()
                .any(|e| e.is_dir && !e.is_symlink && !self.sized.contains(&e.path))
    }

    pub fn poll_loading(&mut self) {
        if let Some(rx) = &self.loading
            && let Ok(r) = rx.try_recv()
        {
            self.loading = None;
            self.apply_loaded(r);
        }
    }

    fn apply_loaded(&mut self, r: Result<Vec<Entry>, String>) {
        match r {
            Ok(mut v) => {
                // Conservar los tamaños de carpetas ya calculados
                if !self.sized.is_empty() {
                    let old: std::collections::HashMap<PathBuf, u64> = self
                        .entries
                        .iter()
                        .filter(|e| e.is_dir && self.sized.contains(&e.path))
                        .map(|e| (e.path.clone(), e.size))
                        .collect();
                    for e in &mut v {
                        if let Some(s) = old.get(&e.path) {
                            e.size = *s;
                        }
                    }
                }
                self.entries = v;
                self.error = None;
                self.sizes_pending = true;
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(e);
            }
        }
        // Quitar de la selección lo que ya no existe
        let existing: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
        if !self.searching_mode {
            self.selected.retain(|p| existing.contains(p));
        }
        self.dir_mtime = dir_mtime(&self.path);
        self.dirty = true;
    }

    pub fn navigate(&mut self, path: PathBuf) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if path == self.path && !self.searching_mode {
            return;
        }
        self.stop_search();
        self.back.push(std::mem::replace(&mut self.path, path));
        self.fwd.clear();
        self.after_move();
    }

    fn after_move(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.filter.clear();
        self.ext_filter = None;
        self.cat_filter = None;
        self.collapsed.clear();
        self.editing_address = false;
        self.renaming = None;
        self.mime_cache = None;
        self.scroll_to_row = Some(0);
        self.load();
    }

    pub fn go_back(&mut self) {
        if let Some(p) = self.back.pop() {
            self.stop_search();
            let old = std::mem::replace(&mut self.path, p);
            self.fwd.push(old.clone());
            self.after_move();
            self.select_only_path(&old);
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(p) = self.fwd.pop() {
            self.stop_search();
            self.back.push(std::mem::replace(&mut self.path, p));
            self.after_move();
        }
    }

    pub fn go_up(&mut self) {
        if let Some(parent) = self.path.parent().map(|p| p.to_path_buf()) {
            let old = self.path.clone();
            self.navigate(parent);
            self.select_only_path(&old);
        }
    }

    /// Selecciona un archivo en cuanto la vista se recalcule.
    pub fn select_only_path(&mut self, p: &Path) {
        self.pending_select = Some(p.to_path_buf());
        self.dirty = true;
    }

    pub fn select_paths(&mut self, paths: &[PathBuf]) {
        self.selected = paths.iter().cloned().collect();
    }

    /// Revisa cada 1,5 s si la carpeta cambió (archivos nuevos, borrados...).
    pub fn poll_changes(&mut self, show_hidden: bool) {
        if show_hidden != self.last_hidden {
            self.last_hidden = show_hidden;
            self.dirty = true;
        }
        let every = if crate::online::is_remote(&self.path) {
            15_000
        } else {
            1500
        };
        if self.last_poll.elapsed().as_millis() < every || self.loading.is_some() {
            return;
        }
        self.last_poll = Instant::now();
        if !self.searching_mode && dir_mtime(&self.path) != self.dir_mtime {
            self.load();
        }
    }

    // ---------------------------------------------------------- búsqueda

    /// Muestra una lista fija de archivos (por ejemplo, todo lo que tiene una etiqueta).
    pub fn show_results(&mut self, title: String, paths: &[PathBuf]) {
        self.stop_search();
        self.results = paths.iter().filter_map(|p| entry_from_path(p)).collect();
        self.results_title = Some(title);
        self.searching_mode = true;
        self.selected.clear();
        self.dirty = true;
    }

    pub fn start_search(&mut self, include_hidden: bool) {
        self.stop_search();
        if self.filter.trim().is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        spawn_search(
            self.path.clone(),
            self.filter.clone(),
            include_hidden,
            tx,
            cancel.clone(),
            done.clone(),
        );
        self.results.clear();
        self.selected.clear();
        self.searching_mode = true;
        self.results_title = None;
        self.search = Some(SearchJob {
            rx,
            cancel,
            done,
            query: self.filter.clone(),
        });
        self.dirty = true;
    }

    pub fn stop_search(&mut self) {
        if let Some(s) = self.search.take() {
            s.cancel.store(true, Ordering::Relaxed);
        }
        if self.searching_mode {
            self.searching_mode = false;
            self.results_title = None;
            self.results.clear();
            self.selected.clear();
            if self.group == GroupBy::Ubicacion {
                self.group = GroupBy::Ninguno;
            }
            self.dirty = true;
        }
    }

    pub fn search_running(&self) -> bool {
        self.search
            .as_ref()
            .map(|s| !s.done.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    pub fn poll_search(&mut self) {
        if let Some(s) = &self.search {
            let mut got = false;
            while let Ok(batch) = s.rx.try_recv() {
                self.results.extend(batch);
                got = true;
            }
            if got {
                self.dirty = true;
            }
        }
    }

    // ---------------------------------------------------------- vista

    /// Recalcula orden, filtros y grupos si algo cambió.
    pub fn recompute(&mut self, show_hidden: bool, folders_first: bool) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let selected_before: Option<PathBuf> = self
            .cursor
            .and_then(|c| self.order.get(c))
            .and_then(|&i| self.source().get(i))
            .map(|e| e.path.clone());

        let live = Matcher::new(if self.searching_mode {
            ""
        } else {
            &self.filter
        });
        let src = self.source();
        let mut idx: Vec<usize> = (0..src.len())
            .filter(|&i| {
                let e = &src[i];
                (show_hidden || !e.hidden)
                    && live.matches(&e.name)
                    && self.cat_filter.map(|c| e.category == c).unwrap_or(true)
                    && self
                        .ext_filter
                        .as_ref()
                        .map(|x| &e.ext == x)
                        .unwrap_or(true)
            })
            .collect();
        let (sort, asc) = (self.sort, self.asc);
        idx.sort_by(|&a, &b| compare(&src[a], &src[b], sort, asc, folders_first));

        let mut rows = Vec::with_capacity(idx.len() + 16);
        let mut order = Vec::with_capacity(idx.len());
        if self.group == GroupBy::Ninguno {
            for i in idx {
                rows.push(Row::Item(i));
                order.push(i);
            }
        } else {
            let mut groups: Vec<(String, String, Vec<usize>)> = Vec::new();
            let mut pos: std::collections::HashMap<String, usize> = Default::default();
            for i in idx {
                let (k, l) = group_of(&src[i], self.group);
                let gi = *pos.entry(k.clone()).or_insert_with(|| {
                    groups.push((k, l, vec![]));
                    groups.len() - 1
                });
                groups[gi].2.push(i);
            }
            groups.sort_by(|a, b| a.0.cmp(&b.0));
            for (k, l, items) in groups {
                let collapsed = self.collapsed.contains(&k);
                let size = items.iter().map(|&i| src[i].size).sum();
                let count = items.len();
                rows.push(Row::Header {
                    key: k,
                    label: l,
                    count,
                    size,
                    collapsed,
                    items: items.clone(),
                });
                if !collapsed {
                    for i in items {
                        rows.push(Row::Item(i));
                        order.push(i);
                    }
                }
            }
        }
        self.rows = rows;
        self.order = order;
        // Mantener el cursor sobre el mismo archivo
        self.cursor = selected_before
            .and_then(|p| self.order.iter().position(|&i| self.source()[i].path == p))
            .or(self.cursor.filter(|&c| c < self.order.len()));
        if let Some(p) = self.pending_select.take()
            && let Some(pos) = self.order.iter().position(|&i| self.source()[i].path == p)
        {
            self.selected.clear();
            self.selected.insert(p);
            self.cursor = Some(pos);
            self.anchor = Some(pos);
            self.scroll_to_row = self.row_of_order(pos);
        }
    }

    pub fn row_of_order(&self, pos: usize) -> Option<usize> {
        let target = *self.order.get(pos)?;
        self.rows
            .iter()
            .position(|r| matches!(r, Row::Item(i) if *i == target))
    }

    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.source()
            .iter()
            .filter(|e| self.selected.contains(&e.path))
            .collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        // En el orden visible
        self.order
            .iter()
            .map(|&i| &self.source()[i])
            .filter(|e| self.selected.contains(&e.path))
            .map(|e| e.path.clone())
            .collect()
    }

    pub fn focused_entry(&self) -> Option<&Entry> {
        if self.selected.len() == 1 {
            let p = self.selected.iter().next()?;
            return self.source().iter().find(|e| &e.path == p);
        }
        None
    }

    /// Clic sobre un elemento (con Ctrl / Shift como en Windows).
    pub fn click_item(&mut self, pos: usize, ctrl: bool, shift: bool) {
        let Some(&i) = self.order.get(pos) else {
            return;
        };
        let path = self.source()[i].path.clone();
        if shift {
            let a = self.anchor.unwrap_or(pos);
            let (lo, hi) = if a <= pos { (a, pos) } else { (pos, a) };
            if !ctrl {
                self.selected.clear();
            }
            for p in lo..=hi {
                let pth = self.source()[self.order[p]].path.clone();
                self.selected.insert(pth);
            }
        } else if ctrl {
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(pos);
        } else {
            self.selected.clear();
            self.selected.insert(path);
            self.anchor = Some(pos);
        }
        self.cursor = Some(pos);
    }

    pub fn toggle_check(&mut self, pos: usize) {
        let Some(&i) = self.order.get(pos) else {
            return;
        };
        let path = self.source()[i].path.clone();
        if !self.selected.remove(&path) {
            self.selected.insert(path);
        }
        self.anchor = Some(pos);
        self.cursor = Some(pos);
    }

    pub fn select_all(&mut self) {
        self.selected = self
            .order
            .iter()
            .map(|&i| self.source()[i].path.clone())
            .collect();
    }

    pub fn invert_selection(&mut self) {
        let all: HashSet<PathBuf> = self
            .order
            .iter()
            .map(|&i| self.source()[i].path.clone())
            .collect();
        self.selected = all.difference(&self.selected).cloned().collect();
    }

    pub fn move_cursor(&mut self, delta: isize, shift: bool) {
        if self.order.is_empty() {
            return;
        }
        let cur = self.cursor.map(|c| c as isize).unwrap_or(-1);
        let n = (cur + delta).clamp(0, self.order.len() as isize - 1) as usize;
        if shift {
            if self.anchor.is_none() {
                self.anchor = self.cursor.or(Some(n));
            }
            let a = self.anchor.unwrap();
            let (lo, hi) = if a <= n { (a, n) } else { (n, a) };
            self.selected = (lo..=hi)
                .map(|p| self.source()[self.order[p]].path.clone())
                .collect();
            self.cursor = Some(n);
        } else {
            self.click_item(n, false, false);
        }
        self.scroll_to_row = self.row_of_order(n);
    }

    pub fn extensions_present(&self) -> Vec<(String, usize)> {
        let mut m: std::collections::BTreeMap<String, usize> = Default::default();
        for e in self.source() {
            if !e.is_dir && !e.ext.is_empty() {
                *m.entry(e.ext.clone()).or_default() += 1;
            }
        }
        m.into_iter().collect()
    }

    pub fn categories_present(&self) -> Vec<(Category, usize)> {
        let mut m: std::collections::BTreeMap<Category, usize> = Default::default();
        for e in self.source() {
            *m.entry(e.category).or_default() += 1;
        }
        m.into_iter().collect()
    }

    pub fn toggle_group(&mut self, key: &str) {
        if !self.collapsed.remove(key) {
            self.collapsed.insert(key.to_string());
        }
        self.dirty = true;
    }
}
