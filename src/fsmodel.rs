//! Modelo de archivos: lectura de carpetas, tipos, orden, agrupación y búsqueda.

use eframe::egui::Color32;
use std::cmp::Ordering;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtOrd};
use std::sync::mpsc::Sender;
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Category {
    Carpeta,
    Documento,
    Pdf,
    Hoja,
    Presentacion,
    Texto,
    Codigo,
    Imagen,
    Audio,
    Video,
    Comprimido,
    Paquete,
    Ejecutable,
    Fuente,
    BaseDatos,
    Otro,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Carpeta => "Carpetas",
            Category::Documento => "Documentos",
            Category::Pdf => "PDF",
            Category::Hoja => "Hojas de cálculo",
            Category::Presentacion => "Presentaciones",
            Category::Texto => "Texto",
            Category::Codigo => "Código",
            Category::Imagen => "Imágenes",
            Category::Audio => "Audio",
            Category::Video => "Vídeos",
            Category::Comprimido => "Comprimidos",
            Category::Paquete => "Instaladores",
            Category::Ejecutable => "Programas",
            Category::Fuente => "Fuentes",
            Category::BaseDatos => "Bases de datos",
            Category::Otro => "Otros",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Category::Carpeta => "📁",
            Category::Documento => "📝",
            Category::Pdf => "📕",
            Category::Hoja => "📊",
            Category::Presentacion => "📽",
            Category::Texto => "📄",
            Category::Codigo => "💻",
            Category::Imagen => "🖼",
            Category::Audio => "🎵",
            Category::Video => "🎬",
            Category::Comprimido => "📦",
            Category::Paquete => "📥",
            Category::Ejecutable => "⚙",
            Category::Fuente => "🔤",
            Category::BaseDatos => "🗄",
            Category::Otro => "📃",
        }
    }

    pub fn color(self, dark: bool) -> Color32 {
        let (l, d) = match self {
            Category::Carpeta => ((0xe0, 0xa8, 0x1e), (0xff, 0xc8, 0x3d)),
            Category::Documento => ((0x2b, 0x57, 0x9a), (0x6d, 0x9e, 0xeb)),
            Category::Pdf => ((0xd0, 0x31, 0x2d), (0xff, 0x6b, 0x66)),
            Category::Hoja => ((0x21, 0x73, 0x46), (0x4c, 0xc3, 0x7f)),
            Category::Presentacion => ((0xc4, 0x3e, 0x1c), (0xff, 0x8a, 0x5c)),
            Category::Texto => ((0x60, 0x60, 0x60), (0xc0, 0xc0, 0xc0)),
            Category::Codigo => ((0x6a, 0x3d, 0xb8), (0xb3, 0x8b, 0xff)),
            Category::Imagen => ((0x00, 0x8a, 0x9e), (0x3d, 0xd6, 0xe8)),
            Category::Audio => ((0xc2, 0x18, 0x5b), (0xff, 0x6f, 0xa8)),
            Category::Video => ((0x8e, 0x24, 0xaa), (0xd0, 0x7b, 0xff)),
            Category::Comprimido => ((0x8d, 0x6e, 0x3f), (0xd9, 0xb3, 0x7a)),
            Category::Paquete => ((0x00, 0x7a, 0x5e), (0x3d, 0xd9, 0xa8)),
            Category::Ejecutable => ((0x45, 0x5a, 0x64), (0x9e, 0xb6, 0xc2)),
            Category::Fuente => ((0x5d, 0x40, 0x37), (0xbc, 0xa0, 0x95)),
            Category::BaseDatos => ((0xb2, 0x6a, 0x00), (0xff, 0xb3, 0x47)),
            Category::Otro => ((0x75, 0x75, 0x75), (0xaa, 0xaa, 0xaa)),
        };
        let c = if dark { d } else { l };
        Color32::from_rgb(c.0, c.1, c.2)
    }
}

pub fn category_for(ext: &str, is_dir: bool, mode: u32) -> Category {
    if is_dir {
        return Category::Carpeta;
    }
    match ext {
        "doc" | "docx" | "odt" | "rtf" | "pages" | "epub" => Category::Documento,
        "pdf" => Category::Pdf,
        "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" | "numbers" => Category::Hoja,
        "ppt" | "pptx" | "odp" | "key" => Category::Presentacion,
        "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "nfo" | "srt" | "vtt" => Category::Texto,
        "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "java" | "c" | "h" | "cpp" | "hpp" | "cs"
        | "go" | "rb" | "php" | "html" | "htm" | "css" | "scss" | "json" | "xml" | "yaml"
        | "yml" | "toml" | "sh" | "bash" | "zsh" | "fish" | "sql" | "kt" | "swift" | "lua"
        | "pl" | "r" | "ipynb" | "vue" | "svelte" | "dart" | "ps1" | "bat" | "gradle" | "lock"
        | "env" | "dockerfile" | "makefile" | "cmake" => Category::Codigo,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" | "tif" | "tiff"
        | "heic" | "heif" | "avif" | "raw" | "cr2" | "nef" | "psd" | "xcf" | "kra" => {
            Category::Imagen
        }
        "mp3" | "wav" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "aac" | "wma" | "mid"
        | "midi" => Category::Audio,
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg" | "3gp"
        | "ts_video" => Category::Video,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "lzma"
        | "cab" | "iso" | "img" => Category::Comprimido,
        "deb" | "rpm" | "flatpak" | "flatpakref" | "snap" | "msi" | "apk" | "pkg" | "dmg" => {
            Category::Paquete
        }
        "appimage" | "exe" | "run" | "bin" | "jar" | "desktop" => Category::Ejecutable,
        "ttf" | "otf" | "woff" | "woff2" => Category::Fuente,
        "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" | "dbf" | "bak" | "dmp" | "frm" | "ibd"
        | "dump" => Category::BaseDatos,
        "" if mode & 0o111 != 0 => Category::Ejecutable,
        _ => Category::Otro,
    }
}

pub fn type_description(e: &Entry) -> String {
    if e.is_dir {
        return "Carpeta de archivos".into();
    }
    if e.ext.is_empty() {
        return if e.category == Category::Ejecutable {
            "Programa".into()
        } else {
            "Archivo".into()
        };
    }
    let named = match e.ext.as_str() {
        "pdf" => "Documento PDF",
        "docx" | "doc" => "Documento de Word",
        "odt" => "Documento de texto ODF",
        "xlsx" | "xls" => "Hoja de cálculo de Excel",
        "ods" => "Hoja de cálculo ODF",
        "pptx" | "ppt" => "Presentación de PowerPoint",
        "txt" => "Documento de texto",
        "md" => "Documento Markdown",
        "png" => "Imagen PNG",
        "jpg" | "jpeg" => "Imagen JPEG",
        "svg" => "Imagen SVG",
        "mp3" => "Audio MP3",
        "mp4" => "Vídeo MP4",
        "mkv" => "Vídeo Matroska",
        "zip" => "Carpeta comprimida ZIP",
        "deb" => "Paquete Debian",
        "rpm" => "Paquete RPM",
        "appimage" => "Aplicación AppImage",
        "sql" => "Script SQL",
        "py" => "Script de Python",
        "rs" => "Código fuente Rust",
        "sh" => "Script de shell",
        "json" => "Archivo JSON",
        "csv" => "Valores separados por comas",
        "iso" => "Imagen de disco",
        _ => "",
    };
    if !named.is_empty() {
        named.to_string()
    } else {
        format!("Archivo {}", e.ext.to_uppercase())
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub stem: String,
    pub ext: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub mode: u32,
    pub category: Category,
}

pub fn split_name(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => {
            (name[..i].to_string(), name[i + 1..].to_lowercase())
        }
        _ => (name.to_string(), String::new()),
    }
}

pub fn entry_from_path(path: &Path) -> Option<Entry> {
    let lmeta = std::fs::symlink_metadata(path).ok()?;
    let is_symlink = lmeta.file_type().is_symlink();
    let meta = if is_symlink {
        std::fs::metadata(path).unwrap_or(lmeta)
    } else {
        lmeta
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let is_dir = meta.is_dir();
    let (stem, ext) = split_name(&name, is_dir);
    let mode = meta.permissions().mode();
    Some(Entry {
        hidden: name.starts_with('.'),
        category: category_for(&ext, is_dir, mode),
        path: path.to_path_buf(),
        name,
        stem,
        ext,
        is_dir,
        is_symlink,
        size: if is_dir { 0 } else { meta.len() },
        modified: meta.modified().ok(),
        created: meta.created().ok(),
        mode,
    })
}

pub fn read_dir(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        if let Some(e) = entry_from_path(&item.path()) {
            out.push(e);
        }
    }
    // Google Drive / OneDrive: cambiar los identificadores por los nombres reales
    if crate::online::needs_display_names(path) {
        let names = crate::online::display_names(path);
        for e in &mut out {
            if let Some(real) = names.get(&e.name) {
                let (stem, ext) = split_name(real, e.is_dir);
                e.category = category_for(&ext, e.is_dir, e.mode);
                e.name = real.clone();
                e.stem = stem;
                e.ext = ext;
                e.hidden = real.starts_with('.');
                crate::online::remember_name(e.path.clone(), real.clone());
            }
        }
    }
    Ok(out)
}

pub fn dir_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

// ----------------------------------------------------------------- orden

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Nombre,
    Extension,
    Tipo,
    Tamano,
    Modificado,
    Creado,
    Ubicacion,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Nombre => "Nombre",
            SortKey::Extension => "Extensión",
            SortKey::Tipo => "Tipo",
            SortKey::Tamano => "Tamaño",
            SortKey::Modificado => "Fecha de modificación",
            SortKey::Creado => "Fecha de creación",
            SortKey::Ubicacion => "Ubicación",
        }
    }
}

/// Comparación "natural": archivo2 va antes que archivo10.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let lx: String = x.to_lowercase().collect();
                let ly: String = y.to_lowercase().collect();
                let o = lx.cmp(&ly);
                if o != Ordering::Equal {
                    return o;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

pub fn compare(a: &Entry, b: &Entry, key: SortKey, asc: bool, folders_first: bool) -> Ordering {
    if folders_first && a.is_dir != b.is_dir {
        return if a.is_dir {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let o = match key {
        SortKey::Nombre => natural_cmp(&a.name, &b.name),
        SortKey::Extension => a
            .ext
            .cmp(&b.ext)
            .then_with(|| natural_cmp(&a.name, &b.name)),
        SortKey::Tipo => type_description(a)
            .cmp(&type_description(b))
            .then_with(|| natural_cmp(&a.name, &b.name)),
        SortKey::Tamano => a
            .size
            .cmp(&b.size)
            .then_with(|| natural_cmp(&a.name, &b.name)),
        SortKey::Modificado => a.modified.cmp(&b.modified),
        SortKey::Creado => a.created.cmp(&b.created),
        SortKey::Ubicacion => a
            .path
            .parent()
            .cmp(&b.path.parent())
            .then_with(|| natural_cmp(&a.name, &b.name)),
    };
    if asc { o } else { o.reverse() }
}

// ----------------------------------------------------------------- agrupar

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupBy {
    Ninguno,
    Tipo,
    Extension,
    Fecha,
    Tamano,
    Letra,
    Ubicacion,
}

impl GroupBy {
    pub fn label(self) -> &'static str {
        match self {
            GroupBy::Ninguno => "(Ninguno)",
            GroupBy::Tipo => "Tipo",
            GroupBy::Extension => "Extensión",
            GroupBy::Fecha => "Fecha de modificación",
            GroupBy::Tamano => "Tamaño",
            GroupBy::Letra => "Nombre (letra inicial)",
            GroupBy::Ubicacion => "Carpeta (en búsquedas)",
        }
    }
}

/// Devuelve (clave de orden, etiqueta) del grupo al que pertenece la entrada.
pub fn group_of(e: &Entry, g: GroupBy) -> (String, String) {
    match g {
        GroupBy::Ninguno => (String::new(), String::new()),
        GroupBy::Tipo => (
            format!("{:02}", e.category as u8),
            e.category.label().to_string(),
        ),
        GroupBy::Extension => {
            if e.is_dir {
                ("0".into(), "Carpetas".into())
            } else if e.ext.is_empty() {
                ("2".into(), "Sin extensión".into())
            } else {
                (format!("1{}", e.ext), format!(".{}", e.ext))
            }
        }
        GroupBy::Fecha => {
            let Some(m) = e.modified else {
                return ("9".into(), "Sin fecha".into());
            };
            let (Some(dt), Ok(now)) = (
                local_time(m),
                jiff::Zoned::try_from(std::time::SystemTime::now()),
            ) else {
                return ("9".into(), "Sin fecha".into());
            };
            let days = dt
                .date()
                .until(now.date())
                .map(|d| d.get_days())
                .unwrap_or(0);
            let (k, l) = if days <= 0 {
                ("0", "Hoy".to_string())
            } else if days == 1 {
                ("1", "Ayer".to_string())
            } else if days < 7 {
                ("2", "Esta semana".to_string())
            } else if days < 14 {
                ("3", "La semana pasada".to_string())
            } else if dt.year() == now.year() && dt.month() == now.month() {
                ("4", "Este mes".to_string())
            } else if dt.year() == now.year() {
                ("5", "Este año".to_string())
            } else {
                return (
                    format!("6{:05}", 99999 - i32::from(dt.year())),
                    format!("Año {}", dt.year()),
                );
            };
            (k.to_string(), l)
        }
        GroupBy::Tamano => {
            if e.is_dir {
                return ("0".into(), "Carpetas".into());
            }
            let mb = 1024 * 1024;
            let (k, l) = match e.size {
                0 => ("1", "Vacíos (0 KB)"),
                s if s < 16 * 1024 => ("2", "Diminutos (< 16 KB)"),
                s if s < mb => ("3", "Pequeños (16 KB – 1 MB)"),
                s if s < 128 * mb => ("4", "Medianos (1 – 128 MB)"),
                s if s < 1024 * mb => ("5", "Grandes (128 MB – 1 GB)"),
                _ => ("6", "Enormes (> 1 GB)"),
            };
            (k.into(), l.into())
        }
        GroupBy::Letra => {
            let c = e.name.trim_start_matches('.').chars().next().unwrap_or('#');
            let up: String = c.to_uppercase().collect();
            if c.is_alphabetic() {
                (format!("1{up}"), up)
            } else if c.is_ascii_digit() {
                ("0".into(), "0 – 9".into())
            } else {
                ("2".into(), "Otros".into())
            }
        }
        GroupBy::Ubicacion => {
            let p = e
                .path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            (p.clone(), p)
        }
    }
}

// ----------------------------------------------------------------- formato

pub fn fmt_size(bytes: u64) -> String {
    const U: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let s = if v < 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    };
    format!("{} {}", s.replace('.', ","), U[i])
}

pub fn fmt_time(t: Option<SystemTime>) -> String {
    match t {
        Some(t) => local_time(t)
            .map(|dt| dt.strftime("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default(),
        None => String::new(),
    }
}

pub fn fmt_mode(mode: u32, is_dir: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_dir { 'd' } else { '-' });
    for shift in [6, 3, 0] {
        let b = (mode >> shift) & 7;
        s.push(if b & 4 != 0 { 'r' } else { '-' });
        s.push(if b & 2 != 0 { 'w' } else { '-' });
        s.push(if b & 1 != 0 { 'x' } else { '-' });
    }
    s
}

pub fn owner_of(path: &Path) -> String {
    std::fs::metadata(path)
        .map(|m| {
            let uid = m.uid();
            let name = std::fs::read_to_string("/etc/passwd").ok().and_then(|p| {
                p.lines().find_map(|l| {
                    let f: Vec<&str> = l.split(':').collect();
                    (f.len() > 2 && f[2] == uid.to_string()).then(|| f[0].to_string())
                })
            });
            name.unwrap_or_else(|| uid.to_string())
        })
        .unwrap_or_default()
}

// ----------------------------------------------------------------- filtros

/// Convierte el texto de búsqueda en un "matcher". Admite comodines (*.pdf, foto??.jpg).
pub struct Matcher {
    re: Option<regex::Regex>,
    plain: String,
}

impl Matcher {
    pub fn new(q: &str) -> Self {
        let q = q.trim();
        if q.contains('*') || q.contains('?') {
            let mut pat = String::from("(?i)^");
            for c in q.chars() {
                match c {
                    '*' => pat.push_str(".*"),
                    '?' => pat.push('.'),
                    c => pat.push_str(&regex::escape(&c.to_string())),
                }
            }
            pat.push('$');
            Matcher {
                re: regex::Regex::new(&pat).ok(),
                plain: String::new(),
            }
        } else {
            Matcher {
                re: None,
                plain: q.to_lowercase(),
            }
        }
    }
    pub fn matches(&self, name: &str) -> bool {
        if let Some(re) = &self.re {
            re.is_match(name)
        } else {
            self.plain.is_empty() || name.to_lowercase().contains(&self.plain)
        }
    }
}

/// Búsqueda recursiva en segundo plano. Manda resultados en lotes.
pub fn spawn_search(
    root: PathBuf,
    query: String,
    include_hidden: bool,
    tx: Sender<Vec<Entry>>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let m = Matcher::new(&query);
        let mut stack = vec![root];
        let mut batch = Vec::new();
        let mut total = 0usize;
        while let Some(dir) = stack.pop() {
            if cancel.load(AtOrd::Relaxed) || total > 50_000 {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in rd.flatten() {
                let name = item.file_name().to_string_lossy().to_string();
                if !include_hidden && name.starts_with('.') {
                    continue;
                }
                let ft = item.file_type().ok();
                let is_dir = ft.map(|t| t.is_dir()).unwrap_or(false);
                if is_dir {
                    stack.push(item.path());
                }
                if m.matches(&name)
                    && let Some(e) = entry_from_path(&item.path())
                {
                    batch.push(e);
                    total += 1;
                }
                if batch.len() >= 200 {
                    let _ = tx.send(std::mem::take(&mut batch));
                }
            }
        }
        if !batch.is_empty() {
            let _ = tx.send(batch);
        }
        done.store(true, AtOrd::Relaxed);
    });
}

// ----------------------------------------------------------------- discos

pub struct DiskSpace {
    pub total: u64,
    pub free: u64,
}

pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    if r != 0 {
        return None;
    }
    let bs = st.f_frsize as u64;
    Some(DiskSpace {
        total: st.f_blocks as u64 * bs,
        free: st.f_bavail as u64 * bs,
    })
}

pub struct Mount {
    pub path: PathBuf,
    pub label: String,
}

pub fn mounts() -> Vec<Mount> {
    let mut v = vec![Mount {
        path: "/".into(),
        label: "Sistema (/)".into(),
    }];
    if let Ok(s) = std::fs::read_to_string("/proc/mounts") {
        for line in s.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 3 {
                continue;
            }
            let mp = f[1].replace("\\040", " ");
            let interesting = mp.starts_with("/media/")
                || mp.starts_with("/run/media/")
                || mp.starts_with("/mnt/");
            if interesting && !v.iter().any(|m| m.path == Path::new(&mp)) {
                let label = Path::new(&mp)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or(mp.clone());
                v.push(Mount {
                    path: mp.into(),
                    label,
                });
            }
        }
    }
    v
}

pub fn trash_files_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Trash").join("files"))
}

/// Tamaño total de una carpeta (recursivo) — para Propiedades.
pub fn dir_size(path: &Path, cancel: &AtomicBool) -> (u64, u64, u64) {
    let mut size = 0;
    let mut files = 0;
    let mut dirs = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        if cancel.load(AtOrd::Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for it in rd.flatten() {
            let Ok(m) = std::fs::symlink_metadata(it.path()) else {
                continue;
            };
            if m.is_dir() {
                dirs += 1;
                stack.push(it.path());
            } else {
                files += 1;
                size += m.len();
            }
        }
    }
    (size, files, dirs)
}

/// Fecha y hora en la zona horaria del sistema
pub fn local_time(t: std::time::SystemTime) -> Option<jiff::Zoned> {
    jiff::Zoned::try_from(t).ok()
}

#[cfg(test)]
mod pruebas_fechas {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn formato_y_grupos_de_fecha() {
        let s = fmt_time(Some(
            SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 400),
        ));
        assert_eq!(s.len(), 16, "formato dd/mm/aaaa hh:mm: {s}");
        assert!(s.contains("/1971"));
        let hoy = local_time(SystemTime::now()).unwrap();
        let hace_3 = local_time(SystemTime::now() - Duration::from_secs(86_400 * 3)).unwrap();
        assert_eq!(hace_3.date().until(hoy.date()).unwrap().get_days(), 3);
    }
}
