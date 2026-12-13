//! Operaciones sobre archivos en segundo plano: copiar, mover, borrar,
//! comprimir, extraer, abrir terminal, etc.

use crate::config::ConflictPolicy;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Progress {
    pub total: u64,
    pub done: u64,
    pub current: String,
    pub errors: Vec<String>,
    pub finished: bool,
    /// (origen, destino, el destino es nuevo) de lo que salió bien — para Deshacer
    pub pairs: Vec<(PathBuf, PathBuf, bool)>,
}

pub struct Job {
    pub title: String,
    pub progress: Arc<Mutex<Progress>>,
    pub cancel: Arc<AtomicBool>,
    pub undo: UndoHint,
}

/// Qué se puede deshacer cuando termine el trabajo.
#[derive(Clone)]
pub enum UndoHint {
    None,
    Copy,
    Move,
    Trash(Vec<PathBuf>),
    Created(Vec<PathBuf>),
}

impl Job {
    pub fn spawn<F>(title: impl Into<String>, f: F) -> Job
    where
        F: FnOnce(&Mutex<Progress>, &AtomicBool) + Send + 'static,
    {
        let progress = Arc::new(Mutex::new(Progress::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (p, c) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            f(&p, &c);
            p.lock().unwrap().finished = true;
        });
        Job {
            title: title.into(),
            progress,
            cancel,
            undo: UndoHint::None,
        }
    }

    pub fn with_undo(mut self, h: UndoHint) -> Job {
        self.undo = h;
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransferMode {
    Copy,
    Move,
}

/// "foto.jpg" -> "foto (2).jpg", "foto (3).jpg"...
pub fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let cand = dir.join(name);
    if fs::symlink_metadata(&cand).is_err() {
        return cand;
    }
    let is_dir = cand.is_dir();
    let (stem, ext) = crate::fsmodel::split_name(name, is_dir);
    // Respeta mayúsculas originales de la extensión
    let ext_orig = if ext.is_empty() {
        String::new()
    } else {
        name[name.len() - ext.len()..].to_string()
    };
    for n in 2.. {
        let new = if ext.is_empty() {
            format!("{stem} ({n})")
        } else {
            format!("{stem} ({n}).{ext_orig}")
        };
        let p = dir.join(&new);
        if fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
    unreachable!()
}

fn total_size(paths: &[PathBuf]) -> u64 {
    let mut t = 0;
    let mut stack: Vec<PathBuf> = paths.to_vec();
    while let Some(p) = stack.pop() {
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if m.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        } else {
            t += m.len();
        }
    }
    t
}

fn copy_file(
    src: &Path,
    dst: &Path,
    prog: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        let _ = fs::remove_file(dst);
        let is_dir = fs::metadata(src).map(|m| m.is_dir()).unwrap_or(false);
        crate::sys::symlink(&target, dst, is_dir)?;
        return Ok(());
    }
    let mut r = fs::File::open(src)?;
    let mut w = fs::File::create(dst)?;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(w);
            let _ = fs::remove_file(dst);
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelado",
            ));
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        prog.lock().unwrap().done += n as u64;
    }
    let _ = fs::set_permissions(dst, meta.permissions());
    if let Ok(m) = meta.modified() {
        let _ = w.set_modified(m);
    }
    Ok(())
}

fn copy_rec(
    src: &Path,
    dst: &Path,
    policy: ConflictPolicy,
    prog: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> std::io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let meta = fs::symlink_metadata(src)?;
    prog.lock().unwrap().current = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if meta.is_dir() {
        // Si la carpeta ya existe se combina (como en Windows)
        if !dst.exists() {
            fs::create_dir_all(dst)?;
            let _ = fs::set_permissions(dst, meta.permissions());
        }
        let names = if crate::online::needs_display_names(src) {
            crate::online::display_names(src)
        } else {
            Default::default()
        };
        for it in fs::read_dir(src)?.flatten() {
            let raw = it.file_name().to_string_lossy().to_string();
            let child_dst = dst.join(names.get(&raw).cloned().unwrap_or(raw));
            if let Err(e) = copy_rec(&it.path(), &child_dst, policy, prog, cancel) {
                prog.lock()
                    .unwrap()
                    .errors
                    .push(format!("{}: {e}", it.path().display()));
            }
        }
        Ok(())
    } else {
        if fs::symlink_metadata(dst).is_ok() {
            match policy {
                ConflictPolicy::Omitir => {
                    prog.lock().unwrap().done += meta.len();
                    return Ok(());
                }
                ConflictPolicy::Renombrar | ConflictPolicy::Preguntar => {
                    let name = dst.file_name().unwrap().to_string_lossy().to_string();
                    let parent = dst.parent().unwrap();
                    return copy_file(src, &unique_name(parent, &name), prog, cancel);
                }
                ConflictPolicy::Reemplazar => {}
            }
        }
        copy_file(src, dst, prog, cancel)
    }
}

pub fn transfer(
    items: Vec<PathBuf>,
    dest_dir: PathBuf,
    mode: TransferMode,
    policy: ConflictPolicy,
    prog: &Mutex<Progress>,
    cancel: &AtomicBool,
) {
    prog.lock().unwrap().total = total_size(&items);
    for src in items {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if src.file_name().is_none() {
            continue;
        }
        let name = crate::online::real_name(&src);
        if dest_dir.starts_with(&src) {
            prog.lock()
                .unwrap()
                .errors
                .push(format!("No se puede poner «{name}» dentro de sí misma"));
            continue;
        }
        let mut dst = dest_dir.join(&name);
        let same_place = src.parent() == Some(dest_dir.as_path());
        if same_place {
            if mode == TransferMode::Move {
                continue;
            }
            dst = unique_name(&dest_dir, &name);
        } else if fs::symlink_metadata(&dst).is_ok() {
            let dst_is_dir = dst.is_dir();
            let src_is_dir = src.is_dir();
            match policy {
                ConflictPolicy::Omitir if !(dst_is_dir && src_is_dir) => {
                    prog.lock().unwrap().done += total_size(std::slice::from_ref(&src));
                    continue;
                }
                ConflictPolicy::Renombrar | ConflictPolicy::Preguntar => {
                    dst = unique_name(&dest_dir, &name)
                }
                ConflictPolicy::Reemplazar if dst_is_dir != src_is_dir => {
                    let r = if dst_is_dir {
                        fs::remove_dir_all(&dst)
                    } else {
                        fs::remove_file(&dst)
                    };
                    if let Err(e) = r {
                        prog.lock().unwrap().errors.push(format!("{name}: {e}"));
                        continue;
                    }
                }
                _ => {}
            }
        }
        if mode == TransferMode::Move && fs::symlink_metadata(&dst).is_err() {
            // Mismo disco: renombrar es instantáneo
            if fs::rename(&src, &dst).is_ok() {
                let mut g = prog.lock().unwrap();
                g.done += total_size(&[dst.clone()]);
                g.pairs.push((src.clone(), dst.clone(), true));
                continue;
            }
        }
        let existed = fs::symlink_metadata(&dst).is_ok();
        let before = prog.lock().unwrap().errors.len();
        if let Err(e) = copy_rec(&src, &dst, policy, prog, cancel) {
            prog.lock().unwrap().errors.push(format!("{name}: {e}"));
        }
        let ok = prog.lock().unwrap().errors.len() == before;
        if mode == TransferMode::Move && ok && !cancel.load(Ordering::Relaxed) {
            let r = if src.is_dir() {
                fs::remove_dir_all(&src)
            } else {
                fs::remove_file(&src)
            };
            if let Err(e) = r {
                prog.lock()
                    .unwrap()
                    .errors
                    .push(format!("No se pudo quitar el original {name}: {e}"));
            }
        }
        if ok && !cancel.load(Ordering::Relaxed) {
            prog.lock()
                .unwrap()
                .pairs
                .push((src.clone(), dst.clone(), !existed));
        }
    }
}

pub fn conflicts(items: &[PathBuf], dest_dir: &Path) -> Vec<String> {
    items
        .iter()
        .filter(|p| p.parent() != Some(dest_dir))
        .filter_map(|p| p.file_name())
        .filter(|n| fs::symlink_metadata(dest_dir.join(n)).is_ok())
        .map(|n| n.to_string_lossy().to_string())
        .collect()
}

pub fn delete_forever(items: Vec<PathBuf>, prog: &Mutex<Progress>, cancel: &AtomicBool) {
    prog.lock().unwrap().total = items.len() as u64;
    for p in items {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        prog.lock().unwrap().current = p.display().to_string();
        let r = if p.is_dir() && !p.is_symlink() {
            fs::remove_dir_all(&p)
        } else {
            fs::remove_file(&p)
        };
        let mut g = prog.lock().unwrap();
        if let Err(e) = r {
            g.errors.push(format!("{}: {e}", p.display()));
        }
        g.done += 1;
    }
}

pub fn to_trash(items: Vec<PathBuf>, prog: &Mutex<Progress>) {
    prog.lock().unwrap().total = items.len() as u64;
    for p in items {
        // En la nube la papelera es la de esa cuenta: se usa gio
        let r = if crate::online::is_remote(&p) {
            Command::new("gio")
                .arg("trash")
                .arg(&p)
                .output()
                .map_err(|e| e.to_string())
                .and_then(|o| {
                    if o.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
                    }
                })
        } else {
            trash::delete(&p).map_err(|e| e.to_string())
        };
        let mut g = prog.lock().unwrap();
        if let Err(e) = r {
            g.errors.push(format!("{}: {e}", p.display()));
        }
        g.done += 1;
    }
}

pub fn restore_from_trash(files: Vec<PathBuf>, prog: &Mutex<Progress>) {
    let names: Vec<String> = files
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    match trash::os_limited::list() {
        Ok(list) => {
            let sel: Vec<_> = list
                .into_iter()
                .filter(|it| {
                    let stem = Path::new(&it.id)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    names.contains(&stem)
                })
                .collect();
            if let Err(e) = trash::os_limited::restore_all(sel) {
                prog.lock()
                    .unwrap()
                    .errors
                    .push(format!("No se pudo restaurar: {e}"));
            }
        }
        Err(e) => prog.lock().unwrap().errors.push(format!("{e}")),
    }
}

pub fn empty_trash(prog: &Mutex<Progress>) {
    match trash::os_limited::list() {
        Ok(list) => {
            if let Err(e) = trash::os_limited::purge_all(list) {
                prog.lock().unwrap().errors.push(format!("{e}"));
            }
        }
        Err(e) => prog.lock().unwrap().errors.push(format!("{e}")),
    }
}

/// Restaura de la papelera los archivos que estaban en estas rutas (para Deshacer).
pub fn restore_by_original(paths: Vec<PathBuf>, prog: &Mutex<Progress>) {
    match trash::os_limited::list() {
        Ok(list) => {
            let mut chosen: Vec<trash::TrashItem> = Vec::new();
            for p in &paths {
                let best = list
                    .iter()
                    .filter(|it| &it.original_path() == p)
                    .max_by_key(|it| it.time_deleted)
                    .cloned();
                match best {
                    Some(it) => chosen.push(it),
                    None => prog
                        .lock()
                        .unwrap()
                        .errors
                        .push(format!("No está en la papelera: {}", p.display())),
                }
            }
            if let Err(e) = trash::os_limited::restore_all(chosen) {
                prog.lock()
                    .unwrap()
                    .errors
                    .push(format!("No se pudo restaurar: {e}"));
            }
        }
        Err(e) => prog.lock().unwrap().errors.push(format!("{e}")),
    }
}

/// Expulsa / desmonta una unidad (USB, disco externo).
pub fn eject(path: &Path) -> Result<(), String> {
    if crate::sys::IS_WINDOWS {
        return crate::sys::eject(path);
    }
    for args in [["mount", "-e"], ["mount", "-u"]] {
        if let Ok(o) = Command::new("gio")
            .env("LC_ALL", "C.UTF-8")
            .args(args)
            .arg(path)
            .output()
            && o.status.success()
        {
            return Ok(());
        }
    }
    let o = Command::new("umount")
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "No se pudo expulsar: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Conecta a un servidor (smb://, sftp://, ftp://, davs://…) con gio y devuelve su carpeta.
pub fn mount_server(uri: &str, user: &str, domain: &str, pass: &str) -> Result<PathBuf, String> {
    if crate::sys::IS_WINDOWS {
        return windows_share(uri, user, domain, pass);
    }
    let root = crate::online::gvfs_root();
    let list = || -> Vec<PathBuf> {
        fs::read_dir(&root)
            .map(|r| r.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    let before = list();
    let mut child = Command::new("gio")
        .env("LC_ALL", "C.UTF-8")
        .args(["mount", uri])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar gio: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // gio pregunta en orden: usuario, dominio (solo smb) y contraseña
        let answers = if uri.starts_with("smb://") {
            format!(
                "{user}\n{}\n{pass}\n",
                if domain.is_empty() {
                    "WORKGROUP"
                } else {
                    domain
                }
            )
        } else if !pass.is_empty() {
            if user.is_empty() {
                format!("{pass}\n")
            } else {
                format!("{user}\n{pass}\n")
            }
        } else {
            String::new()
        };
        let _ = stdin.write_all(answers.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() && !err.to_lowercase().contains("already mounted") {
        return Err(format!("No se pudo conectar: {}", err.trim()));
    }
    let host = uri
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .to_string();
    for _ in 0..20 {
        let now = list();
        if let Some(p) = now.iter().find(|p| !before.contains(p)).or_else(|| {
            now.iter()
                .find(|p| p.to_string_lossy().contains(&format!("host={host}")))
        }) {
            // Si la dirección tenía una carpeta (smb://pc/compartida), entramos a ella
            let share: Vec<&str> = uri
                .split("://")
                .nth(1)
                .unwrap_or("")
                .split('/')
                .skip(1)
                .filter(|s| !s.is_empty())
                .collect();
            let mut target = p.clone();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            for (i, part) in share.iter().enumerate() {
                if i == 0 && name.contains("share=") {
                    continue;
                }
                target.push(crate::ops::percent_decode(part));
            }
            return Ok(if target.is_dir() { target } else { p.clone() });
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err("Se conectó, pero no encontré la carpeta del servidor".into())
}

/// En Windows, smb://servidor/carpeta/sub es la ruta \\servidor\carpeta\sub
pub fn smb_to_unc(uri: &str) -> Option<(PathBuf, PathBuf)> {
    let rest = uri.strip_prefix("smb://")?.trim_end_matches('/');
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let share = PathBuf::from(format!("\\\\{}\\{}", parts[0], parts[1]));
    let full = PathBuf::from(format!("\\\\{}", parts.join("\\")));
    Some((share, full))
}

fn windows_share(uri: &str, user: &str, domain: &str, pass: &str) -> Result<PathBuf, String> {
    let (share, full) = smb_to_unc(uri).ok_or(
        "En Windows se pueden abrir carpetas compartidas: smb://servidor/carpeta \
         (también puedes escribir \\\\servidor\\carpeta en la barra de direcciones)",
    )?;
    crate::sys::connect_share(&share, user, domain, pass)?;
    if full.exists() {
        Ok(full)
    } else {
        Err("Se conectó, pero no se puede abrir esa carpeta".into())
    }
}

// ------------------------------------------------------------ audio y administrador

/// Reproduce un audio con el primer reproductor de consola que haya instalado.
pub fn play_audio(path: &Path) -> Result<std::process::Child, String> {
    if crate::sys::IS_WINDOWS {
        let _ = path;
        return Err("En Windows el audio se reproduce con «Abrir»".into());
    }
    let candidates: [(&str, &[&str]); 6] = [
        ("gst-play-1.0", &["--no-interactive", "-q"]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ("mpv", &["--no-video", "--really-quiet"]),
        ("pw-play", &[]),
        ("paplay", &[]),
        ("cvlc", &["--play-and-exit", "-q"]),
    ];
    for (bin, args) in candidates {
        if which(bin).is_some() {
            return Command::new(bin)
                .args(args)
                .arg(path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("{bin}: {e}"));
        }
    }
    Err("No encontré un reproductor de audio (instala gstreamer1-plugins-base-tools o mpv)".into())
}

fn gui_env() -> Vec<String> {
    let mut v = Vec::new();
    for k in [
        "DISPLAY",
        "XAUTHORITY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "XDG_CURRENT_DESKTOP",
        "LANG",
        "LC_ALL",
    ] {
        if let Ok(val) = std::env::var(k) {
            v.push(format!("{k}={val}"));
        }
    }
    v
}

/// Abre otra ventana del explorador como administrador (root) en esa carpeta.
pub fn admin_open(dir: &Path) -> Result<(), String> {
    if crate::sys::IS_WINDOWS {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        return crate::sys::run_as_admin(&exe, dir);
    }
    if which("pkexec").is_none() {
        return Err("Falta pkexec (polkit)".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new("pkexec")
        .arg("env")
        .args(gui_env())
        .arg(exe)
        .arg(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Edita un archivo del sistema como administrador (admin:// de GNOME o pkexec).
pub fn admin_edit(file: &Path) -> Result<(), String> {
    if crate::sys::IS_WINDOWS {
        return crate::sys::edit_as_admin(file);
    }
    for bin in ["gnome-text-editor", "gedit"] {
        if which(bin).is_some() {
            return Command::new(bin)
                .arg(format!("admin://{}", file.display()))
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
    }
    for bin in ["kate", "xed", "mousepad", "pluma"] {
        if let Some(p) = which(bin) {
            return Command::new("pkexec")
                .arg("env")
                .args(gui_env())
                .arg(p)
                .arg(file)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
    }
    Err("No encontré un editor de texto gráfico".into())
}

/// Contenido de un comprimido sin extraerlo: (nombre, tamaño). Máximo `limit` entradas.
pub fn list_archive(path: &Path, limit: usize) -> Option<(Vec<(String, u64)>, usize)> {
    let lower = path.to_string_lossy().to_lowercase();
    if lower.ends_with(".zip")
        || lower.ends_with(".jar")
        || lower.ends_with(".docx")
        || lower.ends_with(".xlsx")
        || lower.ends_with(".apk")
    {
        let f = fs::File::open(path).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let total = z.len();
        let mut v = Vec::new();
        for i in 0..total.min(limit) {
            if let Ok(e) = z.by_index_raw(i) {
                v.push((
                    e.name().map(|n| n.to_string()).unwrap_or_default(),
                    e.size(),
                ));
            }
        }
        return Some((v, total));
    }
    if lower.contains(".tar") || lower.ends_with(".tgz") {
        let o = crate::sys::cmd("tar").arg("-tvf").arg(path).output().ok()?;
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        let lines: Vec<&str> = text.lines().collect();
        let v = lines
            .iter()
            .take(limit)
            .map(|l| {
                // -rw-r--r-- user/group  1234 2024-01-01 10:00 ruta/archivo
                let f: Vec<&str> = l.split_whitespace().collect();
                let size = f.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                let name = if f.len() >= 6 {
                    f[5..].join(" ")
                } else {
                    l.to_string()
                };
                (name, size)
            })
            .collect();
        return Some((v, lines.len()));
    }
    None
}

/// Primeras filas de un CSV/TSV (respeta comillas).
pub fn read_csv(path: &Path, max_rows: usize) -> Option<Vec<Vec<String>>> {
    let text = crate::thumbs::text_preview(path)?;
    let first = text.lines().next().unwrap_or("");
    let sep = if path.extension().map(|e| e == "tsv").unwrap_or(false)
        || first.matches('\t').count() > first.matches(',').count()
    {
        '\t'
    } else if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    for line in text.lines().take(max_rows) {
        let mut row = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    cur.push('"');
                    chars.next();
                }
                '"' => quoted = !quoted,
                c if c == sep && !quoted => row.push(std::mem::take(&mut cur)),
                c => cur.push(c),
            }
        }
        row.push(cur);
        rows.push(row.into_iter().take(20).collect());
    }
    Some(rows)
}

// ------------------------------------------------------------ comprimir

pub fn compress_zip(
    items: Vec<PathBuf>,
    out: PathBuf,
    prog: &Mutex<Progress>,
    cancel: &AtomicBool,
) {
    use zip::write::SimpleFileOptions;
    prog.lock().unwrap().total = total_size(&items);
    let res = (|| -> zip::result::ZipResult<()> {
        let f = fs::File::create(&out)?;
        let mut zw = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut buf = vec![0u8; 1024 * 1024];
        for root in &items {
            let base = root.parent().unwrap_or(Path::new("/"));
            let mut stack = vec![root.clone()];
            while let Some(p) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(());
                }
                // Dentro de un .zip las carpetas se separan con «/» (también en Windows)
                let rel = p
                    .strip_prefix(base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let meta = fs::symlink_metadata(&p)?;
                let o = opts.unix_permissions(crate::sys::mode(&meta, &p) & 0o7777);
                if meta.is_dir() {
                    zw.add_directory(format!("{rel}/"), o)?;
                    for it in fs::read_dir(&p)?.flatten() {
                        stack.push(it.path());
                    }
                } else if meta.is_file() {
                    prog.lock().unwrap().current = rel.clone();
                    zw.start_file(rel, o)?;
                    let mut r = fs::File::open(&p)?;
                    loop {
                        let n = r.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        zw.write_all(&buf[..n])?;
                        prog.lock().unwrap().done += n as u64;
                    }
                }
            }
        }
        zw.finish()?;
        Ok(())
    })();
    if let Err(e) = res {
        prog.lock()
            .unwrap()
            .errors
            .push(format!("Error al comprimir: {e}"));
    }
    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&out);
    }
}

pub fn compress_tar(items: Vec<PathBuf>, out: PathBuf, prog: &Mutex<Progress>) {
    let base = items[0].parent().unwrap_or(Path::new("/")).to_path_buf();
    let mut cmd = crate::sys::cmd("tar");
    cmd.arg("-czf").arg(&out).arg("-C").arg(&base);
    cmd.arg("--");
    for i in &items {
        if let Some(n) = i.file_name() {
            // «./» delante: un archivo llamado «--algo» no se interpreta como opción de tar
            cmd.arg(Path::new(".").join(n));
        }
    }
    run_cmd(cmd, prog);
}

pub fn extract(archive: PathBuf, prog: &Mutex<Progress>) {
    let parent = archive.parent().unwrap_or(Path::new("/")).to_path_buf();
    let name = archive.file_name().unwrap().to_string_lossy().to_string();
    let lower = name.to_lowercase();
    let stem = [
        "tar.gz", "tar.xz", "tar.bz2", "tar.zst", "tgz", "zip", "tar", "7z", "rar",
    ]
    .iter()
    .find_map(|e| {
        lower
            .strip_suffix(&format!(".{e}"))
            .map(|s| name[..s.len()].to_string())
    })
    .unwrap_or_else(|| format!("{name} (extraído)"));
    let dest = unique_name(&parent, &stem);
    if let Err(e) = fs::create_dir_all(&dest) {
        prog.lock().unwrap().errors.push(format!("{e}"));
        return;
    }
    prog.lock().unwrap().current = name.clone();
    if lower.ends_with(".zip") {
        let r = fs::File::open(&archive)
            .map_err(zip::result::ZipError::from)
            .and_then(zip::ZipArchive::new)
            .and_then(|mut z| z.extract(&dest));
        if let Err(e) = r {
            prog.lock()
                .unwrap()
                .errors
                .push(format!("Error al extraer: {e}"));
        }
    } else if lower.contains(".tar") || lower.ends_with(".tgz") {
        let mut cmd = crate::sys::cmd("tar");
        cmd.arg("--no-same-owner")
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&dest);
        run_cmd(cmd, prog);
    } else if which("7z").is_some() {
        let mut cmd = crate::sys::cmd(which("7z").unwrap_or_else(|| "7z".into()));
        cmd.arg("x")
            .arg(format!("-o{}", dest.display()))
            .arg("-y")
            .arg("--")
            .arg(&archive);
        run_cmd(cmd, prog);
    } else if lower.ends_with(".rar") && which("unrar").is_some() {
        let mut cmd = crate::sys::cmd(which("unrar").unwrap_or_else(|| "unrar".into()));
        cmd.arg("x").arg("--").arg(&archive).arg(&dest);
        run_cmd(cmd, prog);
    } else {
        let _ = fs::remove_dir(&dest);
        prog.lock()
            .unwrap()
            .errors
            .push("Para este formato instala p7zip (sudo dnf install p7zip-plugins / sudo apt install 7zip)".into());
    }
}

fn run_cmd(mut cmd: Command, prog: &Mutex<Progress>) {
    match cmd.stdout(Stdio::null()).stderr(Stdio::piped()).output() {
        Ok(o) if !o.status.success() => prog.lock().unwrap().errors.push(
            String::from_utf8_lossy(&o.stderr)
                .lines()
                .take(3)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Err(e) => prog.lock().unwrap().errors.push(format!("{e}")),
        _ => {}
    }
}

// ------------------------------------------------------------ programas externos

pub fn which(bin: &str) -> Option<PathBuf> {
    crate::sys::which(bin)
}

pub fn open_terminal(dir: &Path, custom: &str) -> Result<String, String> {
    if crate::sys::IS_WINDOWS && custom.trim().is_empty() {
        // Terminal de Windows si está; si no, una ventana de PowerShell en esa carpeta
        if Command::new("wt.exe").arg("-d").arg(dir).spawn().is_ok() {
            return Ok("Terminal de Windows".into());
        }
        return Command::new(crate::sys::default_shell())
            .arg("-NoExit")
            .current_dir(dir)
            .spawn()
            .map(|_| "PowerShell".to_string())
            .map_err(|e| format!("PowerShell: {e}"));
    }
    if !custom.trim().is_empty() {
        let mut parts = custom.split_whitespace();
        let bin = parts.next().unwrap();
        return Command::new(bin)
            .args(parts)
            .current_dir(dir)
            .spawn()
            .map(|_| bin.to_string())
            .map_err(|e| format!("{bin}: {e}"));
    }
    let d = dir.to_string_lossy().to_string();
    let candidates: Vec<(&str, Vec<String>)> = vec![
        (
            "ptyxis",
            vec!["--new-window".into(), format!("--working-directory={d}")],
        ),
        ("gnome-terminal", vec![format!("--working-directory={d}")]),
        ("kgx", vec![format!("--working-directory={d}")]),
        ("konsole", vec!["--workdir".into(), d.clone()]),
        ("xfce4-terminal", vec![format!("--working-directory={d}")]),
        ("tilix", vec!["-w".into(), d.clone()]),
        ("kitty", vec!["--directory".into(), d.clone()]),
        ("alacritty", vec!["--working-directory".into(), d.clone()]),
        ("wezterm", vec!["start".into(), "--cwd".into(), d.clone()]),
        ("xterm", vec![]),
    ];
    for (bin, args) in candidates {
        if which(bin).is_some() {
            return Command::new(bin)
                .args(args)
                .current_dir(dir)
                .spawn()
                .map(|_| bin.to_string())
                .map_err(|e| format!("{bin}: {e}"));
        }
    }
    Err("No encontré ninguna terminal instalada. Configura una en Opciones.".into())
}

pub fn open_in_editor(path: &Path) -> Result<(), String> {
    if crate::sys::IS_WINDOWS {
        let bin = if which("code").is_some() {
            "code"
        } else {
            "notepad.exe"
        };
        return crate::sys::cmd(bin)
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    for bin in [
        "gnome-text-editor",
        "gedit",
        "xed",
        "kate",
        "kwrite",
        "mousepad",
        "pluma",
        "code",
    ] {
        if which(bin).is_some() {
            return Command::new(bin)
                .arg(path)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
    }
    open::that_detached(path).map_err(|e| e.to_string())
}

fn is_elf(path: &Path) -> bool {
    let mut b = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut b))
        .is_ok()
        && b == [0x7f, b'E', b'L', b'F']
}

/// ¿Es un programa que se ejecutaría al abrirlo? (tiene permiso de ejecución y es ELF o AppImage)
pub fn is_program(path: &Path) -> bool {
    // En Windows los programas se abren como en el Explorador, con las protecciones del
    // propio Windows (SmartScreen y el aviso de archivos descargados de internet)
    if crate::sys::IS_WINDOWS {
        return false;
    }
    let exec = fs::metadata(path)
        .map(|m| m.is_file() && crate::sys::mode(&m, path) & 0o111 != 0)
        .unwrap_or(false);
    let lower = path.to_string_lossy().to_lowercase();
    exec && (lower.ends_with(".appimage") || is_elf(path))
}

/// Un programa cuya extensión no es de programa (por ejemplo «foto.jpg» que en realidad es
/// ejecutable). Es un truco común para engañar: se avisa en rojo antes de ejecutarlo.
pub fn disguised_program(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !matches!(
        ext.as_str(),
        "" | "appimage" | "run" | "bin" | "elf" | "x86_64" | "aarch64" | "out"
    ) && ext.len() <= 5
        && !ext.chars().all(|c| c.is_ascii_digit())
}

/// Ejecuta un programa. Solo se llama después de que el usuario lo confirma.
pub fn run_program(path: &Path) -> Result<(), String> {
    Command::new(path)
        .current_dir(path.parent().unwrap_or(Path::new("/")))
        .stdin(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Abre un archivo con la aplicación predeterminada. Nunca ejecuta programas: para eso está
/// `run_program`, que se usa después de pedir confirmación.
pub fn open_file(path: &Path) -> Result<(), String> {
    open::that_detached(path).map_err(|e| e.to_string())
}

pub fn set_executable(path: &Path, on: bool) -> std::io::Result<()> {
    crate::sys::set_executable(path, on)
}

/// Lee rutas pegadas desde el portapapeles del sistema (Nautilus, Nemo, Dolphin o texto).
pub fn parse_clipboard_paths(text: &str) -> (Vec<PathBuf>, bool) {
    let mut cut = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l == "cut" {
            cut = true;
            continue;
        }
        let p = if let Some(rest) = l.strip_prefix("file://") {
            let d = percent_decode(rest);
            let b = d.as_bytes();
            // file:///C:/carpeta → C:\carpeta
            if b.len() > 2 && b[0] == b'/' && b[2] == b':' {
                PathBuf::from(d[1..].replace('/', "\\"))
            } else {
                PathBuf::from(d)
            }
        } else if l.starts_with('/') || (l.len() > 2 && l.as_bytes()[1] == b':') {
            PathBuf::from(l)
        } else {
            continue;
        };
        if p.exists() {
            out.push(p);
        }
    }
    (out, cut)
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn file_uri(path: &Path) -> String {
    crate::sys::file_uri(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("explora-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn zip_ida_y_vuelta() {
        let d = tmpdir("zip");
        fs::create_dir_all(d.join("proyecto/src")).unwrap();
        fs::write(d.join("proyecto/src/main.rs"), "fn main() {}").unwrap();
        fs::write(d.join("proyecto/Cargo.toml"), "[package]").unwrap();
        let prog = Mutex::new(Progress::default());
        let cancel = AtomicBool::new(false);
        compress_zip(
            vec![d.join("proyecto")],
            d.join("proyecto.zip"),
            &prog,
            &cancel,
        );
        assert!(
            prog.lock().unwrap().errors.is_empty(),
            "{:?}",
            prog.lock().unwrap().errors
        );
        fs::rename(d.join("proyecto"), d.join("original")).unwrap();
        extract(d.join("proyecto.zip"), &prog);
        assert!(
            prog.lock().unwrap().errors.is_empty(),
            "{:?}",
            prog.lock().unwrap().errors
        );
        let s = fs::read_to_string(d.join("proyecto/proyecto/src/main.rs")).unwrap();
        assert_eq!(s, "fn main() {}");
    }

    #[test]
    fn copiar_con_conflicto_y_mover() {
        let d = tmpdir("copy");
        fs::create_dir_all(d.join("a")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        fs::write(d.join("a/foto.jpg"), "1").unwrap();
        fs::write(d.join("b/foto.jpg"), "2").unwrap();
        let prog = Mutex::new(Progress::default());
        let cancel = AtomicBool::new(false);
        transfer(
            vec![d.join("a/foto.jpg")],
            d.join("b"),
            TransferMode::Copy,
            ConflictPolicy::Renombrar,
            &prog,
            &cancel,
        );
        assert_eq!(fs::read_to_string(d.join("b/foto (2).jpg")).unwrap(), "1");
        transfer(
            vec![d.join("a/foto.jpg")],
            d.join("b"),
            TransferMode::Move,
            ConflictPolicy::Reemplazar,
            &prog,
            &cancel,
        );
        assert_eq!(fs::read_to_string(d.join("b/foto.jpg")).unwrap(), "1");
        assert!(!d.join("a/foto.jpg").exists());
        // No se puede meter una carpeta dentro de sí misma
        transfer(
            vec![d.join("b")],
            d.join("b"),
            TransferMode::Move,
            ConflictPolicy::Renombrar,
            &prog,
            &cancel,
        );
        assert!(d.join("b").exists());
    }

    #[test]
    fn nombres_y_portapapeles() {
        let d = tmpdir("names");
        fs::write(d.join("doc.txt"), "").unwrap();
        assert_eq!(
            unique_name(&d, "doc.txt").file_name().unwrap(),
            "doc (2).txt"
        );
        let uri = file_uri(&d.join("mi archivo ñ.txt"));
        assert!(uri.contains("mi%20archivo%20%C3%B1.txt"));
        assert_eq!(percent_decode("mi%20archivo%20%C3%B1"), "mi archivo ñ");
        let (paths, cut) = parse_clipboard_paths(&format!(
            "x-special/nautilus-clipboard\ncut\n{}\n",
            file_uri(&d.join("doc.txt"))
        ));
        assert!(cut);
        assert_eq!(paths, vec![d.join("doc.txt")]);
    }
}

#[cfg(all(test, unix))]
mod pruebas_seguridad {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn carpeta(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nexo-seg-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn programas_disfrazados() {
        assert!(disguised_program(Path::new("/x/vacaciones.jpg")));
        assert!(disguised_program(Path::new("/x/factura.pdf")));
        assert!(!disguised_program(Path::new("/x/juego")));
        assert!(!disguised_program(Path::new(
            "/x/Nexo-1.0.0-x86_64.AppImage"
        )));
        assert!(!disguised_program(Path::new("/x/instalador.run")));
        assert!(!disguised_program(Path::new("/x/libfoo.so.1")));
    }

    #[test]
    fn un_elf_con_permiso_es_programa_y_no_se_abre_solo() {
        let d = carpeta("elf");
        let f = d.join("foto.jpg");
        fs::write(&f, b"\x7fELF\x02\x01\x01rest").unwrap();
        assert!(!is_program(&f), "sin permiso de ejecución no es programa");
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_program(&f));
        assert!(disguised_program(&f));
        let texto = d.join("script.sh");
        fs::write(&texto, b"#!/bin/sh\necho hola\n").unwrap();
        fs::set_permissions(&texto, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            !is_program(&texto),
            "un script se abre en el editor, no se ejecuta"
        );
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn tar_no_toma_nombres_como_opciones() {
        if which("tar").is_none() {
            return;
        }
        let d = carpeta("tar");
        let malo = d.join("--checkpoint=1");
        fs::write(&malo, b"contenido").unwrap();
        let out = d.join("salida.tar.gz");
        let prog = Mutex::new(Progress::default());
        compress_tar(vec![malo.clone()], out.clone(), &prog);
        assert!(
            prog.lock().unwrap().errors.is_empty(),
            "{:?}",
            prog.lock().unwrap().errors
        );
        let lista = Command::new("tar").arg("-tzf").arg(&out).output().unwrap();
        assert!(String::from_utf8_lossy(&lista.stdout).contains("--checkpoint=1"));
        let _ = fs::remove_dir_all(d);
    }
}

#[cfg(test)]
mod pruebas_seguridad_todos {
    use super::*;

    fn carpeta(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nexo-seg2-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn zip_con_rutas_peligrosas_no_sale_de_la_carpeta() {
        use std::io::Write;
        let d = carpeta("zip");
        let zp = d.join("malo.zip");
        {
            let mut zw = zip::ZipWriter::new(fs::File::create(&zp).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            zw.start_file("../../fuera.txt", o).unwrap();
            zw.write_all(b"x").unwrap();
            zw.start_file("/tmp/absoluto-nexo.txt", o).unwrap();
            zw.write_all(b"x").unwrap();
            zw.start_file("bien.txt", o).unwrap();
            zw.write_all(b"ok").unwrap();
            zw.finish().unwrap();
        }
        let prog = Mutex::new(Progress::default());
        extract(zp, &prog);
        assert!(!d.parent().unwrap().join("fuera.txt").exists());
        assert!(!Path::new("/tmp/absoluto-nexo.txt").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn smb_se_convierte_en_ruta_de_red() {
        let (share, full) = smb_to_unc("smb://pc/compartida/fotos/2026").unwrap();
        assert_eq!(share, PathBuf::from(r"\\pc\compartida"));
        assert_eq!(full, PathBuf::from(r"\\pc\compartida\fotos\2026"));
        assert!(smb_to_unc("smb://solo-servidor").is_none());
        assert!(smb_to_unc("sftp://pc/x").is_none());
    }
}
