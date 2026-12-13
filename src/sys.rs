//! Diferencias entre sistemas operativos.
//!
//! Todo lo que se hace distinto en Linux y en Windows pasa por aquí, para que el resto del
//! programa no tenga que preguntar en qué sistema está.

use std::ffi::OsStr;
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows::*;

/// Una unidad o punto de montaje para la barra lateral
pub struct Drive {
    pub path: PathBuf,
    pub label: String,
    /// Se puede expulsar (USB, tarjeta, disco externo)
    pub removable: bool,
}

/// Espacio de un disco
pub struct DiskSpace {
    pub total: u64,
    pub free: u64,
}

#[allow(dead_code)]
/// Prefijo de unidad de una ruta («C:» en Windows; vacío en Linux)
pub fn drive_prefix(path: &Path) -> String {
    match path.components().next() {
        Some(Component::Prefix(p)) => p.as_os_str().to_string_lossy().to_uppercase(),
        _ => String::new(),
    }
}

/// Dirección file:// de una ruta (para el portapapeles en formato texto)
pub fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut s = String::from(if text.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for &c in text.as_bytes() {
        if c.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&c) {
            s.push(c as char);
        } else {
            s.push_str(&format!("%{c:02X}"));
        }
    }
    s
}

// =========================================================================== Linux

#[cfg(unix)]
#[allow(dead_code)]
mod unix {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    pub const IS_WINDOWS: bool = false;

    /// Un comando externo
    pub fn cmd(bin: impl AsRef<OsStr>) -> Command {
        Command::new(bin)
    }

    /// Permisos al estilo Unix (rwx)
    pub fn mode(meta: &Metadata, _path: &Path) -> u32 {
        meta.permissions().mode()
    }

    /// En Linux un archivo es oculto si su nombre empieza con punto
    pub fn is_hidden(name: &str, _meta: &Metadata) -> bool {
        name.starts_with('.')
    }

    /// Identificador del disco donde está el archivo (para saber si mover o copiar)
    pub fn device_id(meta: &Metadata, _path: &Path) -> u64 {
        meta.dev()
    }

    /// Identificador único del archivo en el disco (para no contar dos veces un enlace duro)
    pub fn file_id(meta: &Metadata) -> Option<(u64, u64)> {
        Some((meta.dev(), meta.ino()))
    }

    /// Espacio real que ocupa en el disco (bloques), como du
    pub fn size_on_disk(meta: &Metadata) -> u64 {
        if meta.blocks() == 0 {
            meta.len()
        } else {
            (meta.blocks() * 512).max(meta.len().min(4096))
        }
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

    /// La raíz del sistema y los discos montados en /media, /run/media y /mnt
    pub fn drives() -> Vec<Drive> {
        let mut v = vec![Drive {
            path: "/".into(),
            label: "Sistema (/)".into(),
            removable: false,
        }];
        if let Ok(s) = std::fs::read_to_string("/proc/mounts") {
            for line in s.lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                if f.len() < 3 {
                    continue;
                }
                let mp = f[1].replace("\\040", " ");
                let removable = mp.starts_with("/media/") || mp.starts_with("/run/media/");
                let interesting = removable || mp.starts_with("/mnt/");
                if interesting && !v.iter().any(|m| m.path == Path::new(&mp)) {
                    let label = Path::new(&mp)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or(mp.clone());
                    v.push(Drive {
                        path: mp.into(),
                        label,
                        removable,
                    });
                }
            }
        }
        v
    }

    /// Carpeta raíz del sistema
    pub fn system_root() -> PathBuf {
        PathBuf::from("/")
    }

    pub fn is_admin() -> bool {
        unsafe { libc::getuid() == 0 }
    }

    /// ¿Se puede ejecutar este archivo? (para buscar programas en el PATH)
    pub fn is_executable(path: &Path) -> bool {
        path.is_file()
            && std::fs::metadata(path)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
    }

    pub fn which(bin: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|d| d.join(bin))
            .find(|p| is_executable(p))
    }

    /// Shell de la terminal integrada
    pub fn default_shell() -> String {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into())
    }

    /// Lo que se escribe en la terminal integrada para cambiar de carpeta
    pub fn shell_cd(dir: &Path) -> String {
        let p = dir.to_string_lossy().replace('\'', "'\\''");
        // Ctrl+U borra lo que hubiera escrito a medias
        format!("\x15cd '{p}'\r")
    }

    pub fn symlink(target: &Path, dst: &Path, _is_dir: bool) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, dst)
    }

    pub fn set_executable(path: &Path, on: bool) -> std::io::Result<()> {
        let mut p = std::fs::metadata(path)?.permissions();
        let m = p.mode();
        p.set_mode(if on {
            m | ((m & 0o444) >> 2)
        } else {
            m & !0o111
        });
        std::fs::set_permissions(path, p)
    }

    /// Carpeta temporal privada con permisos 700
    pub fn make_private_dir(dir: &Path) -> Option<()> {
        use std::os::unix::fs::DirBuilderExt;
        if !dir.is_dir() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .ok()?;
        }
        let meta = std::fs::symlink_metadata(dir).ok()?;
        if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        Some(())
    }

    // Funciones que solo hacen algo en Windows. Existen también aquí para que el mismo
    // código compile (y se revise) en los dos sistemas.

    pub fn windows_dark_mode() -> Option<bool> {
        None
    }

    pub fn windows_accent() -> Option<(u8, u8, u8)> {
        None
    }

    pub fn run_as_admin(_exe: &Path, _arg: &Path) -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn edit_as_admin(_file: &Path) -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn open_with_dialog(_path: &Path) -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn open_recycle_bin() -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn eject(_path: &Path) -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn connect_share(
        _unc: &Path,
        _user: &str,
        _domain: &str,
        _pass: &str,
    ) -> Result<(), String> {
        Err("Solo en Windows".into())
    }

    pub fn set_clipboard_files(_paths: &[PathBuf], _cut: bool) -> bool {
        false
    }

    pub fn clipboard_files() -> Option<(Vec<PathBuf>, bool)> {
        None
    }

    pub fn cloud_folders() -> Vec<(String, PathBuf)> {
        Vec::new()
    }
}

// =========================================================================== Windows

#[cfg(windows)]
#[allow(dead_code)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{GlobalFree, POINT};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows_sys::Win32::UI::Shell::{
        DROPFILES, IsUserAnAdmin, OPENASINFO, SHOpenWithDialog, ShellExecuteW,
    };

    pub const IS_WINDOWS: bool = true;

    /// Sin esto, cada programa de consola que se llame abre una ventana negra un instante
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 0x0002;

    fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain(Some(0)).collect()
    }

    /// Un comando externo, sin ventana de consola
    pub fn cmd(bin: impl AsRef<OsStr>) -> Command {
        let mut c = Command::new(bin);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }

    fn is_exe_ext(path: &Path) -> bool {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        matches!(ext.as_str(), "exe" | "msi" | "bat" | "cmd" | "com" | "ps1")
    }

    /// Windows no tiene permisos rwx: se arman a partir de «solo lectura» y la extensión
    pub fn mode(meta: &Metadata, path: &Path) -> u32 {
        let mut m = if meta.is_dir() {
            0o755
        } else if meta.permissions().readonly() {
            0o444
        } else {
            0o644
        };
        if meta.is_file() && is_exe_ext(path) {
            m |= 0o111;
        }
        m
    }

    /// En Windows un archivo es oculto si tiene el atributo «Oculto»
    pub fn is_hidden(_name: &str, meta: &Metadata) -> bool {
        meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
    }

    /// La letra de la unidad identifica el disco
    pub fn device_id(_meta: &Metadata, path: &Path) -> u64 {
        drive_prefix(path)
            .bytes()
            .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64))
    }

    pub fn file_id(_meta: &Metadata) -> Option<(u64, u64)> {
        None
    }

    pub fn size_on_disk(meta: &Metadata) -> u64 {
        meta.len()
    }

    pub fn owner_of(_path: &Path) -> String {
        std::env::var("USERNAME").unwrap_or_default()
    }

    pub fn disk_space(path: &Path) -> Option<DiskSpace> {
        let w = wide(path.as_os_str());
        let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut total_free) };
        (ok != 0).then_some(DiskSpace { total, free })
    }

    fn volume_label(root: &str) -> String {
        let w = wide(root);
        let mut name = [0u16; 261];
        let ok = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                name.as_mut_ptr(),
                name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            return String::new();
        }
        let n = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        String::from_utf16_lossy(&name[..n])
    }

    /// Las unidades de Windows: C:, D:, USB, unidades de red…
    pub fn drives() -> Vec<Drive> {
        let mask = unsafe { GetLogicalDrives() };
        let mut v = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let kind = unsafe { GetDriveTypeW(wide(&root).as_ptr()) };
            // Una lectora de CD vacía no tiene etiqueta ni espacio: se salta
            if kind == DRIVE_CDROM && disk_space(Path::new(&root)).is_none() {
                continue;
            }
            let label = volume_label(&root);
            let default = match kind {
                DRIVE_FIXED => "Disco local",
                DRIVE_REMOVABLE => "Unidad USB",
                DRIVE_REMOTE => "Unidad de red",
                DRIVE_CDROM => "Unidad de CD/DVD",
                _ => "Unidad",
            };
            v.push(Drive {
                path: PathBuf::from(&root),
                label: format!(
                    "{} ({letter}:)",
                    if label.is_empty() { default } else { &label }
                ),
                removable: kind == DRIVE_REMOVABLE,
            });
        }
        v
    }

    pub fn system_root() -> PathBuf {
        let d = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{d}\\"))
    }

    pub fn is_admin() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    pub fn is_executable(path: &Path) -> bool {
        path.is_file()
    }

    /// Busca un programa en el PATH probando las extensiones de Windows (.exe, .cmd…)
    pub fn which(bin: &str) -> Option<PathBuf> {
        let exts: Vec<String> = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| e.to_lowercase())
            .collect();
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        // 7-Zip no se agrega al PATH al instalarlo
        for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(d) = std::env::var(pf) {
                dirs.push(PathBuf::from(d).join("7-Zip"));
            }
        }
        for d in dirs {
            let plain = d.join(bin);
            if plain.extension().is_some() && plain.is_file() {
                return Some(plain);
            }
            for e in &exts {
                let p = d.join(format!("{bin}{e}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    /// PowerShell 7 si está instalado; si no, el PowerShell que trae Windows
    pub fn default_shell() -> String {
        if which("pwsh").is_some() {
            "pwsh.exe".into()
        } else {
            "powershell.exe".into()
        }
    }

    pub fn shell_cd(dir: &Path) -> String {
        let p = dir.to_string_lossy().replace('\'', "''");
        // Escape borra lo que hubiera escrito a medias en PowerShell
        format!("\x1bSet-Location -LiteralPath '{p}'\r")
    }

    pub fn symlink(target: &Path, dst: &Path, is_dir: bool) -> std::io::Result<()> {
        if is_dir {
            std::os::windows::fs::symlink_dir(target, dst)
        } else {
            std::os::windows::fs::symlink_file(target, dst)
        }
    }

    pub fn set_executable(_path: &Path, _on: bool) -> std::io::Result<()> {
        Ok(())
    }

    /// En Windows la carpeta de datos del usuario ya es privada
    pub fn make_private_dir(dir: &Path) -> Option<()> {
        std::fs::create_dir_all(dir).ok()
    }

    fn reg_dword(sub: &str, name: &str) -> Option<u32> {
        let sub = wide(sub);
        let name = wide(name);
        let mut data: u32 = 0;
        let mut size: u32 = 4;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut _,
                &mut size,
            )
        };
        (r == 0).then_some(data)
    }

    /// ¿Windows está en modo oscuro? (Configuración → Personalización → Colores)
    pub fn windows_dark_mode() -> Option<bool> {
        reg_dword(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
            "AppsUseLightTheme",
        )
        .map(|v| v == 0)
    }

    /// Color de énfasis de Windows (r, g, b)
    pub fn windows_accent() -> Option<(u8, u8, u8)> {
        // AccentColor se guarda como 0xAABBGGRR
        reg_dword("Software\\Microsoft\\Windows\\DWM", "AccentColor")
            .map(|v| (v as u8, (v >> 8) as u8, (v >> 16) as u8))
    }

    /// Pone una ruta entre comillas para pasarla a otro programa. Una barra al final
    /// (como en «C:\\») se duplica: si no, Windows leería la comilla final como texto.
    pub(super) fn quote_arg(p: &Path) -> String {
        let s = p.to_string_lossy();
        if s.ends_with('\\') {
            format!("\"{s}\\\"")
        } else {
            format!("\"{s}\"")
        }
    }

    fn shell_execute(
        verb: &str,
        file: &Path,
        params: &str,
        dir: Option<&Path>,
    ) -> Result<(), String> {
        let verb = wide(verb);
        let file = wide(file.as_os_str());
        let params = wide(params);
        let dir_w = dir.map(|d| wide(d.as_os_str()));
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                dir_w
                    .as_ref()
                    .map(|d| d.as_ptr())
                    .unwrap_or(std::ptr::null()),
                1,
            )
        };
        if r as isize > 32 {
            Ok(())
        } else if r as isize == 5 {
            Err("Se canceló el permiso de administrador".into())
        } else {
            Err(format!("Windows no pudo abrirlo (código {})", r as isize))
        }
    }

    /// Abre otra ventana de Nexo como administrador (pide permiso con el aviso de Windows)
    pub fn run_as_admin(exe: &Path, arg: &Path) -> Result<(), String> {
        shell_execute("runas", exe, &quote_arg(arg), None)
    }

    /// Edita un archivo como administrador con el Bloc de notas
    pub fn edit_as_admin(file: &Path) -> Result<(), String> {
        shell_execute("runas", Path::new("notepad.exe"), &quote_arg(file), None)
    }

    /// El diálogo «Abrir con» de Windows (también permite elegir la app predeterminada)
    pub fn open_with_dialog(path: &Path) -> Result<(), String> {
        let file = wide(path.as_os_str());
        std::thread::spawn(move || {
            let info = OPENASINFO {
                pcszFile: file.as_ptr(),
                pcszClass: std::ptr::null(),
                // Permitir registrar la app, recordar la elección y abrir el archivo
                oaifInFlags: 0x1 | 0x2 | 0x4,
            };
            unsafe { SHOpenWithDialog(std::ptr::null_mut(), &info) };
        });
        Ok(())
    }

    /// La papelera de reciclaje de Windows, en el Explorador
    pub fn open_recycle_bin() -> Result<(), String> {
        Command::new("explorer.exe")
            .arg("shell:RecycleBinFolder")
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Expulsa una unidad USB con la misma orden que usa el Explorador
    pub fn eject(path: &Path) -> Result<(), String> {
        let drive = drive_prefix(path);
        // Solo «letra:»: así nada más que una letra de unidad llega al comando de PowerShell
        let b = drive.as_bytes();
        if !(b.len() == 2 && b[0].is_ascii_uppercase() && b[1] == b':') {
            return Err("No es una unidad que se pueda expulsar".into());
        }
        let script = format!(
            "(New-Object -ComObject Shell.Application).Namespace(17).ParseName('{drive}').InvokeVerb('Eject')"
        );
        let o = cmd("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(800));
        if !path.exists() {
            Ok(())
        } else if o.status.success() {
            Err(
                "Windows no pudo expulsarla: cierra los archivos que tengas abiertos en ella"
                    .into(),
            )
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    }

    /// Conecta una carpeta compartida de red (\\servidor\carpeta) con usuario y contraseña
    pub fn connect_share(unc: &Path, user: &str, domain: &str, pass: &str) -> Result<(), String> {
        use windows_sys::Win32::NetworkManagement::WNet::{NETRESOURCEW, WNetAddConnection2W};
        let mut remote = wide(unc.as_os_str());
        let mut res: NETRESOURCEW = unsafe { std::mem::zeroed() };
        res.dwType = 1; // RESOURCETYPE_DISK
        res.lpRemoteName = remote.as_mut_ptr();
        let full_user = if user.is_empty() {
            String::new()
        } else if domain.is_empty() || user.contains('\\') {
            user.to_string()
        } else {
            format!("{domain}\\{user}")
        };
        let u = wide(&full_user);
        let p = wide(pass);
        let r = unsafe {
            WNetAddConnection2W(
                &res,
                if pass.is_empty() {
                    std::ptr::null()
                } else {
                    p.as_ptr()
                },
                if full_user.is_empty() {
                    std::ptr::null()
                } else {
                    u.as_ptr()
                },
                0,
            )
        };
        match r {
            0 | 1219 => Ok(()), // 1219: ya había una conexión a ese servidor
            5 | 86 | 1326 => Err("Usuario o contraseña incorrectos".into()),
            53 | 67 => Err("No se encontró el servidor o la carpeta compartida".into()),
            e => Err(format!("Windows no pudo conectar (código {e})")),
        }
    }

    /// Pone archivos en el portapapeles igual que el Explorador, para pegarlos allí
    pub fn set_clipboard_files(paths: &[PathBuf], cut: bool) -> bool {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
            SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock};
        let mut list: Vec<u16> = Vec::new();
        for p in paths {
            list.extend(p.as_os_str().encode_wide());
            list.push(0);
        }
        list.push(0);
        let header = std::mem::size_of::<DROPFILES>();
        let bytes = header + list.len() * 2;
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if h.is_null() {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(h) as *mut u8;
            if ptr.is_null() {
                GlobalFree(h);
                CloseClipboard();
                return false;
            }
            let df = DROPFILES {
                pFiles: header as u32,
                pt: POINT { x: 0, y: 0 },
                fNC: 0,
                fWide: 1,
            };
            std::ptr::write_unaligned(ptr as *mut DROPFILES, df);
            std::ptr::copy_nonoverlapping(
                list.as_ptr() as *const u8,
                ptr.add(header),
                list.len() * 2,
            );
            GlobalUnlock(h);
            // Si Windows acepta los datos, pasan a ser suyos; si no, hay que liberarlos
            if SetClipboardData(CF_HDROP, h).is_null() {
                GlobalFree(h);
                CloseClipboard();
                return false;
            }
            // «Preferred DropEffect»: 2 = mover (cortar), 5 = copiar
            let fmt = RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr());
            let he = GlobalAlloc(GMEM_MOVEABLE, 4);
            if !he.is_null() {
                let pe = GlobalLock(he) as *mut u32;
                if pe.is_null() {
                    GlobalFree(he);
                } else {
                    *pe = if cut { 2 } else { 5 };
                    GlobalUnlock(he);
                    if SetClipboardData(fmt, he).is_null() {
                        GlobalFree(he);
                    }
                }
            }
            CloseClipboard();
        }
        true
    }

    /// Archivos copiados o cortados en el Explorador (y si fue «cortar»)
    pub fn clipboard_files() -> Option<(Vec<PathBuf>, bool)> {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        use windows_sys::Win32::UI::Shell::DragQueryFileW;
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 || OpenClipboard(std::ptr::null_mut()) == 0
            {
                return None;
            }
            let h = GetClipboardData(CF_HDROP);
            let mut out = Vec::new();
            if !h.is_null() {
                let n = DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0);
                for i in 0..n {
                    let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32);
                    out.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
                }
            }
            let fmt = RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr());
            let mut cut = false;
            let he = GetClipboardData(fmt);
            if !he.is_null() {
                let pe = GlobalLock(he) as *const u32;
                if !pe.is_null() {
                    cut = *pe & 2 != 0;
                    GlobalUnlock(he);
                }
            }
            CloseClipboard();
            (!out.is_empty()).then_some((out, cut))
        }
    }

    /// Carpetas de OneDrive, Google Drive, Dropbox e iCloud en Windows
    pub fn cloud_folders() -> Vec<(String, PathBuf)> {
        let mut v: Vec<(String, PathBuf)> = Vec::new();
        let mut add = |kind: &str, p: PathBuf| {
            if p.is_dir() && !v.iter().any(|(_, x)| x == &p) {
                v.push((kind.to_string(), p));
            }
        };
        for var in ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"] {
            if let Ok(p) = std::env::var(var) {
                add("onedrive", PathBuf::from(p));
            }
        }
        if let Some(home) = dirs::home_dir() {
            add("dropbox", home.join("Dropbox"));
            add("icloud", home.join("iCloudDrive"));
            add("google", home.join("Google Drive"));
        }
        // Google Drive para escritorio crea una unidad (normalmente G:) con «Mi unidad»
        for d in drives() {
            for name in ["Mi unidad", "My Drive"] {
                let p = d.path.join(name);
                if p.is_dir() {
                    add("google", p);
                }
            }
        }
        v
    }
}

#[cfg(all(test, windows))]
mod pruebas_windows {
    use super::windows::*;
    use std::path::Path;

    #[test]
    fn rutas_entre_comillas_para_otro_programa() {
        assert_eq!(quote_arg(Path::new(r"C:\")), r#""C:\\""#);
        assert_eq!(quote_arg(Path::new(r"C:\Mis cosas")), r#""C:\Mis cosas""#);
    }

    #[test]
    fn expulsar_solo_acepta_letras_de_unidad() {
        assert!(eject(Path::new(r"\\servidor\it's")).is_err());
    }
}
