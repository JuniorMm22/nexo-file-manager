//! Cuentas en línea de GNOME (Google Drive, OneDrive, Nextcloud…) y carpetas de nube locales.
//!
//! GNOME monta estas cuentas con gvfs en /run/user/<uid>/gvfs/<nombre>. Las cuentas que todavía
//! no se han abierto no están montadas: las leemos de ~/.config/goa-1.0/accounts.conf y las
//! montamos con `gio mount` cuando el usuario hace clic.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Provider {
    Google,
    OneDrive,
    Nextcloud,
    Dropbox,
    Red,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Google => "Google Drive",
            Provider::OneDrive => "OneDrive",
            Provider::Nextcloud => "Nextcloud",
            Provider::Dropbox => "Dropbox",
            Provider::Red => "Ubicación de red",
        }
    }
    pub fn color(self) -> eframe::egui::Color32 {
        use eframe::egui::Color32;
        match self {
            Provider::Google => Color32::from_rgb(0x1e, 0xa3, 0x62),
            Provider::OneDrive => Color32::from_rgb(0x00, 0x78, 0xd4),
            Provider::Nextcloud => Color32::from_rgb(0x00, 0x82, 0xc9),
            Provider::Dropbox => Color32::from_rgb(0x00, 0x61, 0xfe),
            Provider::Red => Color32::from_rgb(0x8a, 0x8a, 0x8a),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Account {
    pub provider: Provider,
    /// Correo o nombre de la cuenta
    pub identity: String,
    /// URI para montarla con gio (google-drive://correo/ …)
    pub uri: Option<String>,
    /// Carpeta donde está montada (si ya está conectada)
    pub path: Option<PathBuf>,
}

impl Account {
    pub fn title(&self) -> String {
        self.provider.label().to_string()
    }
}

/// Donde gvfs monta las cuentas en línea y los servidores (solo Linux)
#[cfg(unix)]
pub fn gvfs_root() -> PathBuf {
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/run/user/{uid}/gvfs"))
}

#[cfg(windows)]
pub fn gvfs_root() -> PathBuf {
    PathBuf::from(r"\\?\nexo-sin-gvfs")
}

pub fn is_remote(p: &Path) -> bool {
    cfg!(unix) && p.starts_with(gvfs_root())
}

/// En Google Drive (y a veces OneDrive) los nombres en disco son identificadores;
/// el nombre real se pide a gvfs.
pub fn needs_display_names(p: &Path) -> bool {
    if let Ok(rest) = p.strip_prefix(gvfs_root())
        && let Some(first) = rest.components().next()
    {
        let s = first.as_os_str().to_string_lossy();
        return s.starts_with("google-drive:") || s.starts_with("onedrive:");
    }
    false
}

fn gio() -> Command {
    let mut c = Command::new("gio");
    c.env("LC_ALL", "C.UTF-8");
    c
}

/// Nombres reales de los archivos de una carpeta remota: nombre_en_disco -> nombre visible.
pub fn display_names(dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(out) = gio()
        .args(["list", "-a", "standard::display-name"])
        .arg(dir)
        .output()
    else {
        return map;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        if let Some(i) = rest.find("standard::display-name=") {
            let disp = rest[i + "standard::display-name=".len()..]
                .trim_end()
                .to_string();
            if !disp.is_empty() && disp != name {
                map.insert(name.to_string(), disp);
            }
        }
    }
    map
}

static NAME_CACHE: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);

pub fn remember_name(path: PathBuf, name: String) {
    let mut g = NAME_CACHE.lock().unwrap();
    g.get_or_insert_with(HashMap::new).insert(path, name);
}

pub fn cached_name(path: &Path) -> Option<String> {
    NAME_CACHE.lock().unwrap().as_ref()?.get(path).cloned()
}

/// Nombre visible de un archivo remoto (para copiarlo con su nombre real).
pub fn real_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if !needs_display_names(path) {
        return raw;
    }
    if let Some(n) = cached_name(path) {
        return n;
    }
    path.parent()
        .and_then(|p| display_names(p).remove(&raw))
        .unwrap_or(raw)
}

fn provider_from_scheme(s: &str) -> Provider {
    match s {
        "google-drive" => Provider::Google,
        "onedrive" => Provider::OneDrive,
        "dav" | "davs" => Provider::Nextcloud,
        _ => Provider::Red,
    }
}

/// "google-drive:host=gmail.com,user=usuario" -> ("google-drive", {"host":"gmail.com","user":"usuario"})
fn parse_gvfs_dir(name: &str) -> (String, HashMap<String, String>) {
    let (scheme, rest) = name.split_once(':').unwrap_or((name, ""));
    let mut kv = HashMap::new();
    for part in rest.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            kv.insert(k.to_string(), crate::ops::percent_decode(v));
        }
    }
    (scheme.to_string(), kv)
}

#[cfg(unix)]
fn goa_accounts() -> Vec<(Provider, String)> {
    let Some(cfg) = dirs::config_dir() else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(cfg.join("goa-1.0").join("accounts.conf")) else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut cur: HashMap<String, String> = HashMap::new();
    let flush = |cur: &mut HashMap<String, String>, out: &mut Vec<(Provider, String)>| {
        if cur.is_empty() {
            return;
        }
        let provider = match cur.get("Provider").map(|s| s.as_str()) {
            Some("google") => Some(Provider::Google),
            Some("ms_graph") | Some("microsoft") | Some("windows_live") => Some(Provider::OneDrive),
            Some("owncloud") | Some("webdav") => Some(Provider::Nextcloud),
            _ => None,
        };
        let files_on = cur.get("FilesEnabled").map(|v| v == "true").unwrap_or(true);
        if let (Some(p), true) = (provider, files_on) {
            let id = cur
                .get("PresentationIdentity")
                .or_else(|| cur.get("Identity"))
                .cloned()
                .unwrap_or_default();
            out.push((p, id));
        }
        cur.clear();
    };
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            flush(&mut cur, &mut out);
            cur.insert("_section".into(), l.to_string());
        } else if let Some((k, v)) = l.split_once('=') {
            cur.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Lee `gio mount -li`: nombre del volumen -> URI para montarlo.
#[cfg(unix)]
fn gio_volumes() -> Vec<(String, String)> {
    let Ok(out) = gio().args(["mount", "-li"]).output() else {
        return vec![];
    };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut v = Vec::new();
    let mut name: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Volume(") {
            name = rest.split_once("): ").map(|(_, n)| n.to_string());
        } else if let Some(rest) = t.strip_prefix("Mount(") {
            name = None;
            if let Some((_, r)) = rest.split_once("): ")
                && let Some((n, uri)) = r.split_once(" -> ")
            {
                v.push((n.to_string(), uri.to_string()));
            }
        } else if let Some(uri) = t.strip_prefix("activation_root=")
            && let Some(n) = name.take()
        {
            v.push((n, uri.to_string()));
        }
    }
    v
}

#[cfg(unix)]
fn guess_uri(p: Provider, identity: &str) -> Option<String> {
    match p {
        Provider::Google => Some(format!("google-drive://{identity}/")),
        Provider::OneDrive => Some(format!("onedrive://{identity}/")),
        _ => None,
    }
}

/// En Windows las nubes son carpetas que sincroniza su propio programa
#[cfg(windows)]
pub fn scan() -> Vec<Account> {
    crate::sys::cloud_folders()
        .into_iter()
        .map(|(kind, path)| {
            let provider = match kind.as_str() {
                "onedrive" => Provider::OneDrive,
                "google" => Provider::Google,
                "dropbox" => Provider::Dropbox,
                _ => Provider::Red,
            };
            let identity = if kind == "icloud" {
                "iCloud Drive".to_string()
            } else {
                path.display().to_string()
            };
            Account {
                provider,
                identity,
                uri: None,
                path: Some(path),
            }
        })
        .collect()
}

#[cfg(unix)]
pub fn scan() -> Vec<Account> {
    let root = gvfs_root();
    let mounted: Vec<(String, HashMap<String, String>, PathBuf)> = std::fs::read_dir(&root)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let (s, kv) = parse_gvfs_dir(&n);
                    (s, kv, e.path())
                })
                .collect()
        })
        .unwrap_or_default();
    let volumes = gio_volumes();
    let mut used = vec![false; mounted.len()];
    let mut out = Vec::new();

    for (provider, identity) in goa_accounts() {
        let (user, host) = identity
            .split_once('@')
            .map(|(u, h)| (u.to_string(), h.to_string()))
            .unwrap_or((identity.clone(), String::new()));
        let scheme_ok = |s: &str| provider_from_scheme(s) == provider;
        let idx = mounted
            .iter()
            .enumerate()
            .position(|(i, (s, kv, _))| {
                !used[i]
                    && scheme_ok(s)
                    && (kv
                        .get("user")
                        .map(|u| u == &user || u == &identity)
                        .unwrap_or(false))
                    && (host.is_empty() || kv.get("host").map(|h| h == &host).unwrap_or(true))
            })
            .or_else(|| {
                // Si solo hay una montada de ese tipo, es esa
                let c: Vec<usize> = mounted
                    .iter()
                    .enumerate()
                    .filter(|(i, (s, _, _))| !used[*i] && scheme_ok(s))
                    .map(|(i, _)| i)
                    .collect();
                (c.len() == 1).then(|| c[0])
            });
        let path = idx.map(|i| {
            used[i] = true;
            mounted[i].2.clone()
        });
        let uri = volumes
            .iter()
            .find(|(n, u)| {
                n == &identity
                    || u.contains(&identity)
                    || (u.contains(&user) && scheme_ok(u.split(':').next().unwrap_or("")))
            })
            .map(|(_, u)| u.clone())
            // Solo se adivina la dirección si gio no respondió nada; si respondió y la cuenta
            // no aparece, es que el sistema no puede montarla (p. ej. Google en GNOME 50).
            .or_else(|| {
                if volumes.is_empty() && mounted.is_empty() {
                    guess_uri(provider, &identity)
                } else {
                    None
                }
            });
        out.push(Account {
            provider,
            identity,
            uri,
            path,
        });
    }

    // Otras ubicaciones montadas (sftp, smb, teléfono por MTP…)
    for (i, (scheme, kv, path)) in mounted.iter().enumerate() {
        if used[i] {
            continue;
        }
        let provider = provider_from_scheme(scheme);
        let who = match (kv.get("user"), kv.get("host")) {
            (Some(u), Some(h)) => format!("{u}@{h}"),
            (None, Some(h)) => h.clone(),
            _ => path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
        };
        let identity = if provider == Provider::Red {
            format!("{scheme}: {who}")
        } else {
            who
        };
        out.push(Account {
            provider,
            identity,
            uri: None,
            path: Some(path.clone()),
        });
    }

    // Montajes de rclone (rclone mount gdrive: ~/GoogleDrive)
    if let Ok(m) = std::fs::read_to_string("/proc/mounts") {
        for line in m.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 3 || f[2] != "fuse.rclone" {
                continue;
            }
            let remote = f[0].trim_end_matches(':').to_lowercase();
            let path = PathBuf::from(f[1].replace("\\040", " "));
            let provider = if remote.contains("onedrive") {
                Provider::OneDrive
            } else if remote.contains("drive")
                || remote.contains("google")
                || remote.contains("gdrive")
            {
                Provider::Google
            } else if remote.contains("dropbox") {
                Provider::Dropbox
            } else {
                Provider::Red
            };
            out.push(Account {
                provider,
                identity: format!("rclone · {}", f[0].trim_end_matches(':')),
                uri: None,
                path: Some(path),
            });
        }
    }

    // Carpetas sincronizadas localmente (cliente onedrive, Insync, Dropbox, Nextcloud…)
    if let Some(home) = dirs::home_dir() {
        for (dir, p) in [
            ("OneDrive", Provider::OneDrive),
            ("Google Drive", Provider::Google),
            ("GoogleDrive", Provider::Google),
            ("Insync", Provider::Google),
            ("Dropbox", Provider::Dropbox),
            ("Nextcloud", Provider::Nextcloud),
        ] {
            let path = home.join(dir);
            let is_rclone = out
                .iter()
                .any(|a| a.path.as_deref() == Some(path.as_path()));
            if path.is_dir() && !is_rclone {
                out.push(Account {
                    provider: p,
                    identity: format!("Carpeta ~/{dir}"),
                    uri: None,
                    path: Some(path),
                });
            }
        }
    }
    out
}

/// Revisa las cuentas cada 8 segundos en segundo plano (gio puede tardar).
pub fn spawn_watcher(ctx: eframe::egui::Context) -> Arc<Mutex<Vec<Account>>> {
    let state = Arc::new(Mutex::new(Vec::new()));
    let s2 = state.clone();
    std::thread::spawn(move || {
        loop {
            let v = scan();
            *s2.lock().unwrap() = v;
            ctx.request_repaint();
            std::thread::sleep(Duration::from_secs(8));
        }
    });
    state
}

/// Monta una cuenta con `gio mount` y espera a que aparezca su carpeta.
pub fn mount(acc: &Account) -> Result<PathBuf, String> {
    let uri = acc.uri.clone().ok_or("No sé cómo conectar esta cuenta")?;
    let out = gio()
        .args(["mount", &uri])
        .output()
        .map_err(|e| format!("No se pudo ejecutar gio: {e}"))?;
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let low = err.to_lowercase();
    let already = low.contains("already mounted") || low.contains("ya está montado");
    if !out.status.success() && !already {
        // A veces gio responde con error pero la cuenta igual queda montada
        std::thread::sleep(Duration::from_millis(800));
        if let Some(p) = scan()
            .into_iter()
            .find(|a| a.provider == acc.provider && a.identity == acc.identity)
            .and_then(|a| a.path)
        {
            return Ok(p);
        }
        let hint = if acc.provider == Provider::Google
            && (low.contains("not mountable")
                || low.contains("no es montable")
                || low.contains("not supported"))
        {
            "\n\nGNOME 50 (Fedora 44 en adelante) ya no trae Google Drive en Archivos. Usa rclone para montarlo en ~/GoogleDrive y el explorador lo mostrará solo (ver README)."
        } else if low.contains("not supported")
            || low.contains("not mountable")
            || low.contains("no se admite")
        {
            "\n\nPosible causa: falta el soporte de cuentas en línea para Archivos. En Fedora: sudo dnf install gvfs-goa"
        } else if low.contains("credentials")
            || low.contains("token")
            || low.contains("credenciales")
        {
            "\n\nPosible causa: la sesión de la cuenta venció. Ábrela en Configuración → Cuentas en línea e inicia sesión de nuevo."
        } else {
            ""
        };
        return Err(format!(
            "No se pudo conectar {} ({uri}):\n{}{hint}",
            acc.provider.label(),
            err.trim()
        ));
    }
    for _ in 0..20 {
        if let Some(p) = scan()
            .into_iter()
            .find(|a| a.provider == acc.provider && a.identity == acc.identity)
            .and_then(|a| a.path)
        {
            return Ok(p);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(format!(
        "{} se conectó, pero no encontré su carpeta en {}",
        acc.provider.label(),
        gvfs_root().display()
    ))
}

/// Nombre bonito para la raíz de una cuenta montada (para la barra de dirección).
pub fn friendly_root(path: &Path, accounts: &[Account]) -> Option<(String, PathBuf)> {
    let rest = path.strip_prefix(gvfs_root()).ok()?;
    let first = rest.components().next()?;
    let root = gvfs_root().join(first.as_os_str());
    if let Some(a) = accounts
        .iter()
        .find(|a| a.path.as_deref() == Some(root.as_path()))
    {
        return Some((format!("☁ {}", a.title()), root));
    }
    let (scheme, kv) = parse_gvfs_dir(&first.as_os_str().to_string_lossy());
    let label = match provider_from_scheme(&scheme) {
        Provider::Red => format!("🌐 {}", kv.get("host").cloned().unwrap_or(scheme)),
        p => format!("☁ {}", p.label()),
    };
    Some((label, root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_carpeta_gvfs() {
        let (s, kv) = parse_gvfs_dir("google-drive:host=gmail.com,user=usuario");
        assert_eq!(s, "google-drive");
        assert_eq!(kv["host"], "gmail.com");
        assert_eq!(kv["user"], "usuario");
        assert_eq!(provider_from_scheme("onedrive"), Provider::OneDrive);
    }
}
