//! Etiquetas de colores para archivos y carpetas (se guardan en ~/.config/nexo/etiquetas.json).

use eframe::egui::Color32;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const TAGS: [(&str, (u8, u8, u8)); 7] = [
    ("Rojo", (0xe5, 0x39, 0x35)),
    ("Naranja", (0xfb, 0x8c, 0x00)),
    ("Amarillo", (0xfd, 0xd8, 0x35)),
    ("Verde", (0x43, 0xa0, 0x47)),
    ("Azul", (0x1e, 0x88, 0xe5)),
    ("Morado", (0x8e, 0x24, 0xaa)),
    ("Gris", (0x9e, 0x9e, 0x9e)),
];

pub fn color(i: u8) -> Color32 {
    let (r, g, b) = TAGS.get(i as usize).map(|t| t.1).unwrap_or((128, 128, 128));
    Color32::from_rgb(r, g, b)
}

pub fn name(i: u8) -> &'static str {
    TAGS.get(i as usize).map(|t| t.0).unwrap_or("?")
}

#[derive(Default)]
pub struct TagStore {
    map: HashMap<PathBuf, u8>,
    pub dirty: bool,
}

fn file() -> Option<PathBuf> {
    crate::config::app_dir().map(|d| d.join("etiquetas.json"))
}

impl TagStore {
    pub fn load() -> Self {
        let map = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        TagStore { map, dirty: false }
    }

    pub fn get(&self, p: &Path) -> Option<u8> {
        self.map.get(p).copied()
    }

    pub fn set(&mut self, p: &Path, tag: Option<u8>) {
        match tag {
            Some(t) => {
                self.map.insert(p.to_path_buf(), t);
            }
            None => {
                self.map.remove(p);
            }
        }
        self.dirty = true;
    }

    /// Cuando algo se renombra o se mueve con el explorador, la etiqueta lo sigue.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        let keys: Vec<PathBuf> = self
            .map
            .keys()
            .filter(|k| k.starts_with(from))
            .cloned()
            .collect();
        for k in keys {
            if let Some(t) = self.map.remove(&k) {
                let rel = k.strip_prefix(from).unwrap_or(Path::new(""));
                let new = if rel.as_os_str().is_empty() {
                    to.to_path_buf()
                } else {
                    to.join(rel)
                };
                self.map.insert(new, t);
                self.dirty = true;
            }
        }
    }

    pub fn with_tag(&mut self, t: u8) -> Vec<PathBuf> {
        // De paso se limpian las etiquetas de archivos que ya no existen
        let before = self.map.len();
        self.map
            .retain(|p, _| std::fs::symlink_metadata(p).is_ok() || crate::online::is_remote(p));
        if self.map.len() != before {
            self.dirty = true;
        }
        let mut v: Vec<PathBuf> = self
            .map
            .iter()
            .filter(|(_, x)| **x == t)
            .map(|(p, _)| p.clone())
            .collect();
        v.sort();
        v
    }

    pub fn counts(&self) -> [usize; 7] {
        let mut c = [0; 7];
        for &t in self.map.values() {
            if (t as usize) < 7 {
                c[t as usize] += 1;
            }
        }
        c
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if let Some(f) = file() {
            if let Some(p) = f.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Ok(s) = serde_json::to_string(&self.map) {
                let _ = std::fs::write(f, s);
            }
        }
        self.dirty = false;
    }
}
