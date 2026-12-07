//! «Abrir con…»: aplicaciones instaladas (.desktop), tipo MIME y aplicación predeterminada.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct DesktopApp {
    /// Identificador, p. ej. "org.gnome.TextEditor.desktop"
    pub id: String,
    pub name: String,
    pub file: PathBuf,
    pub mimes: Vec<String>,
}

fn app_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = dirs::data_dir() {
        v.push(d.join("applications"));
        v.push(d.join("flatpak/exports/share/applications"));
    }
    v.push("/var/lib/flatpak/exports/share/applications".into());
    v.push("/var/lib/snapd/desktop/applications".into());
    if let Ok(x) = std::env::var("XDG_DATA_DIRS") {
        for d in x.split(':').filter(|d| !d.is_empty()) {
            v.push(PathBuf::from(d).join("applications"));
        }
    }
    v.push("/usr/local/share/applications".into());
    v.push("/usr/share/applications".into());
    v
}

fn parse_desktop(path: &Path) -> Option<DesktopApp> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_main = false;
    let mut name = None;
    let mut name_es = None;
    let mut mimes = Vec::new();
    let mut has_exec = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_main = l == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Name[es]" | "Name[es_CO]" => name_es = Some(v.trim().to_string()),
            "MimeType" => {
                mimes = v
                    .split(';')
                    .filter(|m| !m.is_empty())
                    .map(|m| m.to_string())
                    .collect()
            }
            "Exec" => has_exec = true,
            "NoDisplay" | "Hidden" if v.trim() == "true" => return None,
            "Type" if v.trim() != "Application" => return None,
            _ => {}
        }
    }
    if !has_exec {
        return None;
    }
    Some(DesktopApp {
        id: path.file_name()?.to_string_lossy().to_string(),
        name: name_es.or(name)?,
        file: path.to_path_buf(),
        mimes,
    })
}

pub fn load_apps() -> Vec<DesktopApp> {
    let mut seen: HashMap<String, DesktopApp> = HashMap::new();
    for d in app_dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "desktop").unwrap_or(false) {
                let id = e.file_name().to_string_lossy().to_string();
                // El primero que aparece gana (los del usuario tienen prioridad)
                if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(id)
                    && let Some(a) = parse_desktop(&p)
                {
                    e.insert(a);
                }
            }
        }
    }
    let mut v: Vec<DesktopApp> = seen.into_values().collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}

pub fn spawn_loader() -> Arc<Mutex<Vec<DesktopApp>>> {
    let s = Arc::new(Mutex::new(Vec::new()));
    let s2 = s.clone();
    std::thread::spawn(move || {
        *s2.lock().unwrap() = load_apps();
    });
    s
}

pub fn mime_of(path: &Path) -> String {
    if path.is_dir() {
        return "inode/directory".into();
    }
    if let Ok(o) = Command::new("gio")
        .env("LC_ALL", "C.UTF-8")
        .args(["info", "-a", "standard::content-type"])
        .arg(path)
        .output()
    {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some(m) = line.trim().strip_prefix("standard::content-type:") {
                return m.trim().to_string();
            }
        }
    }
    if let Ok(o) = Command::new("xdg-mime")
        .args(["query", "filetype"])
        .arg(path)
        .output()
    {
        let m = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !m.is_empty() {
            return m;
        }
    }
    "application/octet-stream".into()
}

pub fn default_app(mime: &str) -> Option<String> {
    let o = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// ¿La app sirve para este tipo? (incluye «texto plano» para código y comodines como image/*)
pub fn handles(app: &DesktopApp, mime: &str) -> bool {
    let major = mime.split('/').next().unwrap_or("");
    app.mimes.iter().any(|m| {
        m == mime
            || (m.ends_with("/*") && m.trim_end_matches("/*") == major)
            || (m == "text/plain"
                && (major == "text"
                    || mime.contains("script")
                    || mime.ends_with("json")
                    || mime.ends_with("xml")
                    || mime.ends_with("sql")
                    || mime.ends_with("x-shellscript")))
    })
}

pub fn launch(app: &DesktopApp, files: &[PathBuf]) -> Result<(), String> {
    let mut c = Command::new("gio");
    c.arg("launch").arg(&app.file);
    for f in files {
        c.arg(f);
    }
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir con {}: {e}", app.name))
}

pub fn set_default(app: &DesktopApp, mime: &str) -> Result<(), String> {
    let o = Command::new("xdg-mime")
        .args(["default", &app.id, mime])
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}
