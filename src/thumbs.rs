//! Miniaturas y vistas previas en segundo plano.
//! Usa: el decodificador de imágenes, la caché de miniaturas de GNOME
//! (~/.cache/thumbnails), pdftoppm para PDF y ffmpegthumbnailer para vídeos.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};

type Key = (PathBuf, u32);

pub enum Thumb {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct Thumbs {
    map: HashMap<Key, Thumb>,
    tx: Sender<(Key, Option<ColorImage>)>,
    rx: Receiver<(Key, Option<ColorImage>)>,
    queue: VecDeque<Key>,
    in_flight: usize,
    ctx: egui::Context,
}

const DECODABLE: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "jfif"];

pub fn can_thumb(ext: &str) -> bool {
    DECODABLE.contains(&ext)
        || matches!(
            ext,
            "pdf"
                | "mp4"
                | "mkv"
                | "webm"
                | "avi"
                | "mov"
                | "m4v"
                | "svg"
                | "tif"
                | "tiff"
                | "heic"
                | "avif"
        )
}

impl Thumbs {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        Self {
            map: HashMap::new(),
            tx,
            rx,
            queue: VecDeque::new(),
            in_flight: 0,
            ctx,
        }
    }

    pub fn get(&mut self, path: &Path, size: u32) -> Option<TextureHandle> {
        let key = (path.to_path_buf(), size);
        // No descargamos archivos de la nube solo para hacer miniaturas
        if crate::online::is_remote(path) {
            self.map.entry(key).or_insert(Thumb::Failed);
            return None;
        }
        match self.map.get(&key) {
            Some(Thumb::Ready(t)) => Some(t.clone()),
            Some(_) => None,
            None => {
                if self.map.len() > 3000 {
                    self.map.clear();
                }
                self.map.insert(key.clone(), Thumb::Loading);
                self.queue.push_back(key);
                self.pump();
                None
            }
        }
    }

    pub fn is_failed(&self, path: &Path, size: u32) -> bool {
        matches!(
            self.map.get(&(path.to_path_buf(), size)),
            Some(Thumb::Failed)
        )
    }

    pub fn invalidate(&mut self, path: &Path) {
        self.map.retain(|k, _| k.0 != path);
    }

    fn pump(&mut self) {
        while self.in_flight < 4 {
            // Lo último que se pidió es lo que está en pantalla: se atiende primero.
            let Some(key) = self.queue.pop_back() else {
                break;
            };
            self.in_flight += 1;
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let img = load(&key.0, key.1);
                let _ = tx.send((key, img));
                ctx.request_repaint();
            });
        }
    }

    pub fn poll(&mut self) {
        while let Ok((key, img)) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            let v = match img {
                Some(ci) => Thumb::Ready(self.ctx.load_texture(
                    format!("thumb:{}:{}", key.0.display(), key.1),
                    ci,
                    TextureOptions::LINEAR,
                )),
                None => Thumb::Failed,
            };
            self.map.insert(key, v);
        }
        if self.queue.len() > 400 {
            // Si el usuario se movió rápido, descartamos pedidos viejos.
            let drop_n = self.queue.len() - 400;
            for k in self.queue.drain(..drop_n) {
                self.map.remove(&k);
            }
        }
        self.pump();
    }
}

fn to_color_image(img: image::DynamicImage, size: u32) -> ColorImage {
    let img = if img.width() > size || img.height() > size {
        img.thumbnail(size, size)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    )
}

fn load(path: &Path, size: u32) -> Option<ColorImage> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if DECODABLE.contains(&ext.as_str())
        && let Ok(img) = image::open(path)
    {
        return Some(to_color_image(img, size));
    }
    // Caché de miniaturas del escritorio (la que llenan Nautilus/Nemo)
    let uri = crate::ops::file_uri(path);
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    if let Some(cache) = dirs::cache_dir() {
        for sub in ["xx-large", "x-large", "large", "normal"] {
            let p = cache
                .join("thumbnails")
                .join(sub)
                .join(format!("{hash}.png"));
            if let Ok(img) = image::open(&p) {
                return Some(to_color_image(img, size));
            }
        }
    }
    let tmp = private_tmp()?.join(format!("{hash}-{size}"));
    if ext == "pdf" && crate::ops::which("pdftoppm").is_some() {
        let ok = Command::new("pdftoppm")
            .args([
                "-png",
                "-f",
                "1",
                "-l",
                "1",
                "-singlefile",
                "-scale-to",
                &size.to_string(),
            ])
            .arg(path)
            .arg(&tmp)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let png = tmp.with_extension("png");
        if ok {
            let r = image::open(&png).ok().map(|i| to_color_image(i, size));
            let _ = std::fs::remove_file(png);
            return r;
        }
    }
    if matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v")
        && crate::ops::which("ffmpegthumbnailer").is_some()
    {
        let png = tmp.with_extension("png");
        let ok = Command::new("ffmpegthumbnailer")
            .arg("-i")
            .arg(path)
            .arg("-o")
            .arg(&png)
            .args(["-s", &size.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            let r = image::open(&png).ok().map(|i| to_color_image(i, size));
            let _ = std::fs::remove_file(png);
            return r;
        }
    }
    None
}

/// Primeras líneas de un archivo de texto para la vista previa.
pub fn text_preview(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 24 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.iter().take(4096).filter(|&&b| b == 0).count() > 0 {
        return None;
    }
    let s = String::from_utf8_lossy(&buf).to_string();
    let bad = s.chars().filter(|&c| c == '\u{FFFD}').count();
    if bad > s.len() / 20 + 2 {
        return None;
    }
    Some(s)
}

/// Carpeta temporal solo para este usuario (permisos 700) dentro de ~/.cache/nexo.
/// No se usa /tmp, que es compartido: otro usuario del equipo podría dejar ahí un enlace
/// con el mismo nombre para que pdftoppm o ffmpegthumbnailer sobrescriban otro archivo.
fn private_tmp() -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = dirs::cache_dir()?.join("nexo").join("tmp");
    if !dir.is_dir() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .ok()?;
    }
    let meta = std::fs::symlink_metadata(&dir).ok()?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Some(dir)
}
