//! Herramientas: análisis de espacio (tipo TreeSize / WizTree) y buscador de duplicados.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// ================================================================ espacio

pub struct Node {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    pub files: u64,
    pub children: Vec<Node>,
}

pub struct ScanState {
    pub scanned_bytes: AtomicU64,
    pub scanned_files: AtomicU64,
    pub current: Mutex<String>,
    pub result: Mutex<Option<Node>>,
    pub cancel: AtomicBool,
    pub done: AtomicBool,
}

/// Cuántos archivos sueltos se guardan por carpeta; el resto se junta en «Otros archivos».
const MAX_FILES_PER_DIR: usize = 60;

fn scan_dir(path: &Path, dev: u64, st: &ScanState) -> Node {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    let mut node = Node {
        name,
        path: path.to_path_buf(),
        size: 0,
        is_dir: true,
        files: 0,
        children: vec![],
    };
    if st.cancel.load(Ordering::Relaxed) {
        return node;
    }
    if let Ok(mut g) = st.current.try_lock() {
        *g = path.display().to_string();
    }
    let Ok(rd) = std::fs::read_dir(path) else {
        return node;
    };
    let mut files: Vec<Node> = Vec::new();
    for it in rd.flatten() {
        let Ok(m) = std::fs::symlink_metadata(it.path()) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            // No cruzar a otros discos ni a /proc, /sys…
            if crate::sys::device_id(&m, &it.path()) != dev {
                continue;
            }
            let child = scan_dir(&it.path(), dev, st);
            node.size += child.size;
            node.files += child.files;
            node.children.push(child);
        } else {
            // Espacio real en disco (bloques), como du
            let sz = crate::sys::size_on_disk(&m);
            node.size += sz;
            node.files += 1;
            st.scanned_bytes.fetch_add(sz, Ordering::Relaxed);
            st.scanned_files.fetch_add(1, Ordering::Relaxed);
            files.push(Node {
                name: it.file_name().to_string_lossy().to_string(),
                path: it.path(),
                size: sz,
                is_dir: false,
                files: 1,
                children: vec![],
            });
        }
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.size));
    if files.len() > MAX_FILES_PER_DIR {
        let rest: Vec<Node> = files.split_off(MAX_FILES_PER_DIR);
        let n = rest.len() as u64;
        let s: u64 = rest.iter().map(|f| f.size).sum();
        files.push(Node {
            name: format!("({n} archivos más pequeños)"),
            path: path.to_path_buf(),
            size: s,
            is_dir: false,
            files: n,
            children: vec![],
        });
    }
    node.children.extend(files);
    node.children.sort_by_key(|c| std::cmp::Reverse(c.size));
    node
}

pub fn spawn_scan(root: PathBuf, ctx: eframe::egui::Context) -> Arc<ScanState> {
    let st = Arc::new(ScanState {
        scanned_bytes: AtomicU64::new(0),
        scanned_files: AtomicU64::new(0),
        current: Mutex::new(String::new()),
        result: Mutex::new(None),
        cancel: AtomicBool::new(false),
        done: AtomicBool::new(false),
    });
    let s2 = st.clone();
    std::thread::spawn(move || {
        let dev = std::fs::metadata(&root)
            .map(|m| crate::sys::device_id(&m, &root))
            .unwrap_or(0);
        let node = scan_dir(&root, dev, &s2);
        *s2.result.lock().unwrap() = Some(node);
        s2.done.store(true, Ordering::Relaxed);
        ctx.request_repaint();
    });
    st
}

impl Node {
    /// Busca un nodo por la ruta de índices (para entrar a subcarpetas).
    pub fn at(&self, trail: &[usize]) -> &Node {
        let mut n = self;
        for &i in trail {
            match n.children.get(i) {
                Some(c) => n = c,
                None => break,
            }
        }
        n
    }

    /// Quita un hijo (por ejemplo, tras enviarlo a la papelera) y descuenta su tamaño en el camino.
    pub fn remove(&mut self, trail: &[usize], idx: usize) {
        self.remove_rec(trail, idx);
    }

    /// Baja por la ruta, quita el hijo y, al volver, descuenta su tamaño en cada carpeta
    /// del camino. Devuelve (tamaño, archivos) de lo quitado.
    fn remove_rec(&mut self, trail: &[usize], idx: usize) -> Option<(u64, u64)> {
        let removed = match trail.split_first() {
            Some((&i, rest)) => self.children.get_mut(i)?.remove_rec(rest, idx)?,
            None => {
                if idx >= self.children.len() {
                    return None;
                }
                let r = self.children.remove(idx);
                (r.size, r.files)
            }
        };
        self.size = self.size.saturating_sub(removed.0);
        self.files = self.files.saturating_sub(removed.1);
        Some(removed)
    }
}

/// Algoritmo "squarified treemap": reparte el rectángulo en rectángulos lo más cuadrados posible.
pub fn squarify(sizes: &[u64], rect: eframe::egui::Rect) -> Vec<eframe::egui::Rect> {
    use eframe::egui::{Rect, pos2};
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    let mut out = vec![Rect::NOTHING; sizes.len()];
    if total <= 0.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return out;
    }
    let area = rect.width() as f64 * rect.height() as f64;
    let vals: Vec<f64> = sizes.iter().map(|&s| s as f64 / total * area).collect();
    let mut free = rect;
    let mut i = 0;
    while i < vals.len() {
        let short = free.width().min(free.height()) as f64;
        if short <= 0.0 {
            break;
        }
        let worst = |row: &[f64]| -> f64 {
            let s: f64 = row.iter().sum();
            let mx = row.iter().cloned().fold(0.0, f64::max);
            let mn = row.iter().cloned().fold(f64::MAX, f64::min);
            if s <= 0.0 || mn <= 0.0 {
                return f64::MAX;
            }
            ((short * short * mx) / (s * s)).max((s * s) / (short * short * mn))
        };
        let mut j = i + 1;
        while j < vals.len() && worst(&vals[i..=j]) <= worst(&vals[i..j]) {
            j += 1;
        }
        let row = &vals[i..j];
        let s: f64 = row.iter().sum();
        let horizontal = free.width() >= free.height();
        if horizontal {
            // Columna a la izquierda
            let w = (s / free.height() as f64) as f32;
            let mut y = free.top();
            for (k, v) in row.iter().enumerate() {
                let h = (*v / s * free.height() as f64) as f32;
                out[i + k] = Rect::from_min_max(pos2(free.left(), y), pos2(free.left() + w, y + h));
                y += h;
            }
            free = Rect::from_min_max(pos2(free.left() + w, free.top()), free.max);
        } else {
            // Fila arriba
            let h = (s / free.width() as f64) as f32;
            let mut x = free.left();
            for (k, v) in row.iter().enumerate() {
                let w = (*v / s * free.width() as f64) as f32;
                out[i + k] = Rect::from_min_max(pos2(x, free.top()), pos2(x + w, free.top() + h));
                x += w;
            }
            free = Rect::from_min_max(pos2(free.left(), free.top() + h), free.max);
        }
        i = j;
    }
    out
}

// ================================================================ duplicados

pub struct DupState {
    pub phase: Mutex<String>,
    pub done_files: AtomicU64,
    pub total_files: AtomicU64,
    pub groups: Mutex<Option<Vec<Vec<PathBuf>>>>,
    pub cancel: AtomicBool,
}

fn quick_hash(p: &Path, limit: usize) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut ctx = md5::Context::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut read_total = 0usize;
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        ctx.consume(&buf[..n]);
        read_total += n;
        if limit > 0 && read_total >= limit {
            break;
        }
    }
    Some(format!("{:x}", ctx.finalize()))
}

/// Busca archivos con el mismo contenido: primero por tamaño, luego por el inicio y luego completo.
pub fn spawn_duplicates(
    root: PathBuf,
    include_hidden: bool,
    min_size: u64,
    ctx: eframe::egui::Context,
) -> Arc<DupState> {
    let st = Arc::new(DupState {
        phase: Mutex::new("Buscando archivos…".into()),
        done_files: AtomicU64::new(0),
        total_files: AtomicU64::new(0),
        groups: Mutex::new(None),
        cancel: AtomicBool::new(false),
    });
    let s = st.clone();
    std::thread::spawn(move || {
        let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        let mut seen_inodes = std::collections::HashSet::new();
        let mut stack = vec![root];
        while let Some(d) = stack.pop() {
            if s.cancel.load(Ordering::Relaxed) {
                return;
            }
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for it in rd.flatten() {
                let name = it.file_name();
                if !include_hidden && name.to_string_lossy().starts_with('.') {
                    continue;
                }
                let Ok(m) = std::fs::symlink_metadata(it.path()) else {
                    continue;
                };
                if m.is_dir() {
                    stack.push(it.path());
                } else if m.is_file() && m.len() >= min_size {
                    // Los enlaces duros apuntan al mismo archivo: no son duplicados
                    let unseen = match crate::sys::file_id(&m) {
                        Some(id) => seen_inodes.insert(id),
                        None => true,
                    };
                    if unseen {
                        by_size.entry(m.len()).or_default().push(it.path());
                    }
                }
            }
        }
        let candidates: Vec<Vec<PathBuf>> = by_size.into_values().filter(|v| v.len() > 1).collect();
        s.total_files.store(
            candidates.iter().map(|v| v.len() as u64).sum(),
            Ordering::Relaxed,
        );
        *s.phase.lock().unwrap() = "Comparando contenido…".into();
        let mut groups = Vec::new();
        for group in candidates {
            if s.cancel.load(Ordering::Relaxed) {
                return;
            }
            // Paso 1: primeros 64 KB
            let mut by_head: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in group {
                if let Some(h) = quick_hash(&p, 64 * 1024) {
                    by_head.entry(h).or_default().push(p);
                }
                s.done_files.fetch_add(1, Ordering::Relaxed);
            }
            // Paso 2: contenido completo
            for (_, g) in by_head.into_iter().filter(|(_, g)| g.len() > 1) {
                let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
                for p in g {
                    if let Some(h) = quick_hash(&p, 0) {
                        by_full.entry(h).or_default().push(p);
                    }
                }
                groups.extend(by_full.into_values().filter(|g| g.len() > 1));
            }
            ctx.request_repaint();
        }
        // Los que más espacio desperdician primero
        groups.sort_by_key(|g| {
            let sz = std::fs::metadata(&g[0]).map(|m| m.len()).unwrap_or(0);
            std::cmp::Reverse(sz * (g.len() as u64 - 1))
        });
        *s.groups.lock().unwrap() = Some(groups);
        ctx.request_repaint();
    });
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Rect, pos2};

    #[test]
    fn treemap_cubre_el_area() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(600.0, 400.0));
        let rs = squarify(&[500, 300, 100, 60, 40], r);
        let area: f32 = rs.iter().map(|x| x.area()).sum();
        assert!((area - r.area()).abs() < 1.0, "{area}");
        assert!(rs[0].area() > rs[1].area());
    }

    #[test]
    fn encuentra_duplicados() {
        let d = std::env::temp_dir().join(format!("explora-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), "igual igual").unwrap();
        std::fs::write(d.join("sub/b.txt"), "igual igual").unwrap();
        std::fs::write(d.join("c.txt"), "distinto!!!").unwrap();
        let ctx = eframe::egui::Context::default();
        let st = spawn_duplicates(d.clone(), false, 1, ctx);
        for _ in 0..100 {
            if st.groups.lock().unwrap().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let g = st.groups.lock().unwrap().clone().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].len(), 2);
    }
}

#[cfg(test)]
mod pruebas_arbol {
    use super::*;

    fn hoja(nombre: &str, size: u64) -> Node {
        Node {
            name: nombre.into(),
            path: nombre.into(),
            size,
            is_dir: false,
            files: 1,
            children: Vec::new(),
        }
    }

    #[test]
    fn quitar_descuenta_en_todo_el_camino() {
        let sub = Node {
            name: "sub".into(),
            path: "sub".into(),
            size: 30,
            is_dir: true,
            files: 2,
            children: vec![hoja("a", 10), hoja("b", 20)],
        };
        let mut raiz = Node {
            name: "raiz".into(),
            path: "raiz".into(),
            size: 35,
            is_dir: true,
            files: 3,
            children: vec![sub, hoja("c", 5)],
        };
        raiz.remove(&[0], 1);
        assert_eq!(raiz.size, 15);
        assert_eq!(raiz.files, 2);
        assert_eq!(raiz.children[0].size, 10);
        assert_eq!(raiz.children[0].children.len(), 1);
        // Rutas que no existen no cambian nada
        raiz.remove(&[7], 0);
        raiz.remove(&[0], 9);
        assert_eq!(raiz.size, 15);
    }
}
