//! Particiones y discos sin montar (por ejemplo, la partición de Zorin desde Fedora).
//! Se listan con `lsblk` y se montan con `udisksctl`, que pide la contraseña con el diálogo del sistema.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Debug)]
pub struct Partition {
    pub device: String,
    pub label: String,
    pub fstype: String,
    pub size: u64,
    #[allow(dead_code)]
    pub removable: bool,
}

const USEFUL_FS: [&str; 9] = [
    "ext4", "ext3", "ext2", "btrfs", "xfs", "ntfs", "ntfs3", "vfat", "exfat",
];

fn walk(v: &Value, out: &mut Vec<Partition>, parent_removable: bool) {
    let removable = parent_removable
        || v.get("rm").and_then(|x| x.as_bool()).unwrap_or(false)
        || v.get("hotplug").and_then(|x| x.as_bool()).unwrap_or(false);
    let fstype = v
        .get("fstype")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let mounted = v
        .get("mountpoints")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .any(|m| m.as_str().map(|s| !s.is_empty()).unwrap_or(false))
        })
        .unwrap_or(false);
    let size = v.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
    let parttype = v
        .get("parttypename")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_lowercase();
    let is_efi =
        parttype.contains("efi") || (fstype == "vfat" && size < 1024 * 1024 * 1024 && !removable);
    let is_recovery = parttype.contains("recovery") || parttype.contains("reserved");
    if USEFUL_FS.contains(&fstype.as_str())
        && !mounted
        && !is_efi
        && !is_recovery
        && size > 64 * 1024 * 1024
    {
        let label = v
            .get("label")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let gb = size as f64 / 1_073_741_824.0;
        let label = label.unwrap_or_else(|| {
            let kind = match fstype.as_str() {
                "ntfs" | "ntfs3" => "Windows",
                "vfat" | "exfat" => "USB",
                _ => "Linux",
            };
            format!("Disco {kind} de {:.0} GB", gb)
        });
        out.push(Partition {
            device: v
                .get("path")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            label,
            fstype: fstype.clone(),
            size,
            removable,
        });
    }
    if let Some(children) = v.get("children").and_then(|x| x.as_array()) {
        for c in children {
            walk(c, out, removable);
        }
    }
}

/// Particiones con un sistema de archivos útil que no están montadas.
pub fn unmounted() -> Vec<Partition> {
    // En Windows todas las particiones que Windows entiende ya tienen letra
    if cfg!(windows) {
        return Vec::new();
    }
    let Ok(o) = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,PATH,LABEL,FSTYPE,SIZE,MOUNTPOINTS,TYPE,PARTTYPENAME,HOTPLUG,RM",
        ])
        .output()
    else {
        return vec![];
    };
    let Ok(v) = serde_json::from_slice::<Value>(&o.stdout) else {
        return vec![];
    };
    let mut out = Vec::new();
    if let Some(devs) = v.get("blockdevices").and_then(|x| x.as_array()) {
        for d in devs {
            // zram y loop (snaps) no interesan
            let name = d.get("name").and_then(|x| x.as_str()).unwrap_or("");
            if name.starts_with("zram") || name.starts_with("loop") {
                continue;
            }
            walk(d, &mut out, false);
        }
    }
    out
}

/// Monta la partición y devuelve dónde quedó (normalmente /run/media/usuario/ETIQUETA).
pub fn mount(device: &str) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return Err("En Windows las unidades se montan solas".into());
    }
    let o = Command::new("udisksctl")
        .env("LC_ALL", "C.UTF-8")
        .args(["mount", "-b", device])
        .output()
        .map_err(|e| format!("No se pudo ejecutar udisksctl: {e}"))?;
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    // "Mounted /dev/nvme0n1p5 at /run/media/usuario/abcd"
    if let Some(i) = out.find(" at ") {
        let p = out[i + 4..].trim().trim_end_matches('.').to_string();
        return Ok(PathBuf::from(p));
    }
    // Ya estaba montada: "...is already mounted at `/run/media/...'"
    if let Some(i) = err.find("already mounted at") {
        let p: String = err[i + 18..]
            .trim()
            .trim_matches(|c| c == '`' || c == '\'' || c == '.' || c == ' ')
            .to_string();
        let p = p
            .split('\'')
            .next()
            .unwrap_or(&p)
            .trim_matches('`')
            .to_string();
        return Ok(PathBuf::from(p));
    }
    if err.contains("NotAuthorized") || err.contains("dismissed") {
        return Err("Se canceló la autorización (contraseña).".into());
    }
    Err(format!("No se pudo montar {device}: {}", err.trim()))
}

/// Si la partición tiene un Linux instalado, devuelve su nombre (p. ej. «Zorin OS 18»).
pub fn os_name(root: &std::path::Path) -> Option<String> {
    for f in ["etc/os-release", "usr/lib/os-release"] {
        if let Ok(s) = std::fs::read_to_string(root.join(f)) {
            for l in s.lines() {
                if let Some(v) = l.strip_prefix("PRETTY_NAME=") {
                    return Some(v.trim_matches('"').to_string());
                }
            }
        }
    }
    if root.join("Windows").join("System32").is_dir() {
        return Some("Windows".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_particion_de_zorin() {
        let j: Value = serde_json::from_str(r#"{"blockdevices":[{"name":"nvme0n1","path":"/dev/nvme0n1","label":null,"fstype":null,"size":512110190592,"mountpoints":[null],"type":"disk","parttypename":null,"hotplug":false,"rm":false,
          "children":[
            {"name":"nvme0n1p1","path":"/dev/nvme0n1p1","label":null,"fstype":"vfat","size":536870912,"mountpoints":["/boot/efi"],"type":"part","parttypename":"EFI System","hotplug":false,"rm":false},
            {"name":"nvme0n1p2","path":"/dev/nvme0n1p2","label":null,"fstype":"ext4","size":268435456000,"mountpoints":[null],"type":"part","parttypename":"Linux filesystem","hotplug":false,"rm":false},
            {"name":"nvme0n1p3","path":"/dev/nvme0n1p3","label":"fedora","fstype":"btrfs","size":240000000000,"mountpoints":["/home","/"],"type":"part","parttypename":"Linux filesystem","hotplug":false,"rm":false}
          ]}]}"#).unwrap();
        let mut out = vec![];
        for d in j["blockdevices"].as_array().unwrap() {
            walk(d, &mut out, false);
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].device, "/dev/nvme0n1p2");
        assert_eq!(out[0].label, "Disco Linux de 250 GB");
    }
}
