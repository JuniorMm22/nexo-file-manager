//! Terminal integrada: un shell real (pseudo-terminal) dibujado dentro del explorador.

use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, Rounding, Sense, Stroke, pos2, vec2};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

pub struct Terminal {
    parser: vt100::Parser,
    rx: Receiver<Vec<u8>>,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    pub exited: bool,
    size: (u16, u16),
    scroll: usize,
    pub focused: bool,
    pub title: String,
}

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap()
}

impl Terminal {
    pub fn spawn(cwd: &Path, ctx: egui::Context) -> Result<Terminal, String> {
        let (rows, cols) = (24u16, 100u16);
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("No se pudo crear la terminal: {e}"))?;
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
        let mut cmd = CommandBuilder::new(&shell);
        let dir = if cwd.is_dir() {
            cwd.to_path_buf()
        } else {
            dirs::home_dir().unwrap_or_else(|| "/".into())
        };
        cmd.cwd(&dir);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("No se pudo abrir {shell}: {e}"))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            let _ = tx.send(Vec::new()); // fin
            ctx.request_repaint();
        });
        let title = shell.rsplit('/').next().unwrap_or("bash").to_string();
        Ok(Terminal {
            parser: vt100::Parser::new(nz(rows), nz(cols), 5000),
            rx,
            writer,
            master: pair.master,
            child,
            exited: false,
            size: (rows, cols),
            scroll: 0,
            focused: true,
            title,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) {
        if !self.exited {
            let _ = self.writer.write_all(bytes);
            let _ = self.writer.flush();
        }
        self.scroll = 0;
    }

    /// Cambia de carpeta escribiendo `cd` en el shell.
    pub fn cd(&mut self, dir: &Path) {
        let p = dir.to_string_lossy().replace('\'', "'\\''");
        // Ctrl+U borra lo que hubiera escrito a medias
        self.write(format!("\x15cd '{p}'\r").as_bytes());
    }

    fn pump(&mut self) {
        while let Ok(b) = self.rx.try_recv() {
            if b.is_empty() {
                self.exited = true;
            } else {
                self.parser.process(&b);
            }
        }
        if !self.exited
            && let Ok(Some(_)) = self.child.try_wait()
        {
            self.exited = true;
        }
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) != self.size && rows > 1 && cols > 1 {
            self.size = (rows, cols);
            let _ = self.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
            self.parser.set_size(nz(rows), nz(cols));
        }
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// Convierte los eventos de teclado de egui en bytes para el shell.
    fn handle_input(&mut self, ui: &egui::Ui) {
        let app_cursor = self.parser.screen().application_cursor();
        let bracketed = self.parser.screen().bracketed_paste();
        let events = ui.input(|i| i.events.clone());
        let mut out: Vec<u8> = Vec::new();
        for ev in events {
            match ev {
                egui::Event::Text(t) => out.extend_from_slice(t.as_bytes()),
                egui::Event::Paste(t) => {
                    if bracketed {
                        out.extend_from_slice(b"\x1b[200~");
                        out.extend_from_slice(t.as_bytes());
                        out.extend_from_slice(b"\x1b[201~");
                    } else {
                        out.extend_from_slice(t.as_bytes());
                    }
                }
                // egui convierte Ctrl+C / Ctrl+X en «copiar/cortar»; en una terminal son señales
                egui::Event::Copy => out.push(0x03),
                egui::Event::Cut => out.push(0x18),
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let seq: Option<&[u8]> = match key {
                        Key::Enter => Some(b"\r"),
                        Key::Backspace => Some(if modifiers.ctrl { b"\x17" } else { b"\x7f" }),
                        Key::Tab => Some(if modifiers.shift { b"\x1b[Z" } else { b"\t" }),
                        Key::Escape => Some(b"\x1b"),
                        Key::ArrowUp => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
                        Key::ArrowDown => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
                        Key::ArrowRight => Some(if modifiers.ctrl {
                            b"\x1b[1;5C"
                        } else if app_cursor {
                            b"\x1bOC"
                        } else {
                            b"\x1b[C"
                        }),
                        Key::ArrowLeft => Some(if modifiers.ctrl {
                            b"\x1b[1;5D"
                        } else if app_cursor {
                            b"\x1bOD"
                        } else {
                            b"\x1b[D"
                        }),
                        Key::Home => Some(b"\x1b[H"),
                        Key::End => Some(b"\x1b[F"),
                        Key::PageUp if !modifiers.shift => Some(b"\x1b[5~"),
                        Key::PageDown if !modifiers.shift => Some(b"\x1b[6~"),
                        Key::Delete => Some(b"\x1b[3~"),
                        Key::Insert => Some(b"\x1b[2~"),
                        Key::F1 => Some(b"\x1bOP"),
                        Key::F2 => Some(b"\x1bOQ"),
                        Key::F3 => Some(b"\x1bOR"),
                        Key::F4 => Some(b"\x1bOS"),
                        Key::F5 => Some(b"\x1b[15~"),
                        Key::F10 => Some(b"\x1b[21~"),
                        _ => None,
                    };
                    if let Some(s) = seq {
                        out.extend_from_slice(s);
                    } else if modifiers.ctrl && !modifiers.shift {
                        // Ctrl+letra -> carácter de control (Ctrl+D, Ctrl+L, Ctrl+R, Ctrl+Z…)
                        let name = key.name();
                        if name.len() == 1 {
                            let c = name.chars().next().unwrap().to_ascii_lowercase();
                            if c.is_ascii_lowercase() && c != 'c' && c != 'x' && c != 'v' {
                                out.push((c as u8) & 0x1f);
                            }
                        }
                    }
                    // Mayús+RePág / AvPág: mover la vista por el historial
                    if modifiers.shift && key == Key::PageUp {
                        self.scroll = (self.scroll + self.size.0 as usize / 2)
                            .min(self.parser.screen().scrollback_capacity());
                    }
                    if modifiers.shift && key == Key::PageDown {
                        self.scroll = self.scroll.saturating_sub(self.size.0 as usize / 2);
                    }
                }
                _ => {}
            }
        }
        if !out.is_empty() {
            if self.exited {
                // Cualquier tecla después de terminar no hace nada; el panel ofrece reiniciar
            } else {
                self.write(&out);
            }
        }
    }

    /// Dibuja la terminal en el espacio disponible. Devuelve true si se hizo clic (para darle foco).
    pub fn ui(&mut self, ui: &mut egui::Ui, dark: bool, accent: Color32) -> egui::Response {
        self.pump();
        let font = FontId::monospace(13.0);
        let (cw, ch) = ui.fonts(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let inner = rect.shrink(6.0);
        let cols = ((inner.width() / cw).floor() as u16).max(10);
        let rows = ((inner.height() / ch).floor() as u16).max(3);
        self.resize(rows, cols);

        if resp.clicked() || resp.drag_started() {
            self.focused = true;
        }
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 0.5 {
                let lines = (dy / ch).round() as i64;
                let cap = self.parser.screen().scrollback_capacity() as i64;
                self.scroll = (self.scroll as i64 + lines).clamp(0, cap) as usize;
            }
        }
        if self.focused {
            self.handle_input(ui);
        }
        self.parser.screen_mut().set_scrollback(self.scroll);
        let scroll_real = self.parser.screen().scrollback();
        self.scroll = scroll_real;

        let bg = if dark {
            Color32::from_rgb(0x12, 0x12, 0x14)
        } else {
            Color32::from_rgb(0xfb, 0xfb, 0xfc)
        };
        let fg_default = if dark {
            Color32::from_gray(220)
        } else {
            Color32::from_gray(30)
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, Rounding::same(4.0), bg);
        if self.focused {
            painter.rect_stroke(
                rect.shrink(0.5),
                Rounding::same(4.0),
                Stroke::new(1.0_f32, accent),
            );
        }

        let screen = self.parser.screen();
        let (srows, scols) = screen.size();
        for r in 0..srows.get() {
            let y = inner.top() + r as f32 * ch;
            let mut c = 0u16;
            while c < scols.get() {
                let Some(cell) = screen.cell(r, c) else { break };
                if cell.is_wide_continuation() {
                    c += 1;
                    continue;
                }
                let mut fg = color(cell.fgcolor(), fg_default, bg, dark, true);
                let mut bgc = color(cell.bgcolor(), fg_default, bg, dark, false);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bgc);
                }
                if cell.bold()
                    && matches!(cell.fgcolor(), vt100::Color::Idx(0..=7))
                    && let vt100::Color::Idx(i) = cell.fgcolor()
                {
                    fg = ansi(i + 8, dark);
                }
                if cell.dim() {
                    fg = fg.gamma_multiply(0.6);
                }
                let w = if cell.is_wide() { 2.0 } else { 1.0 };
                let x = inner.left() + c as f32 * cw;
                if bgc != bg {
                    painter.rect_filled(
                        Rect::from_min_size(pos2(x, y), vec2(cw * w, ch)),
                        Rounding::ZERO,
                        bgc,
                    );
                }
                let txt = cell.contents();
                if !txt.is_empty() && txt != " " {
                    painter.text(pos2(x, y), Align2::LEFT_TOP, txt, font.clone(), fg);
                }
                if cell.underline() {
                    painter.hline(x..=x + cw * w, y + ch - 1.0, Stroke::new(1.0_f32, fg));
                }
                c += if cell.is_wide() { 2 } else { 1 };
            }
        }
        // Cursor
        if !screen.hide_cursor() && scroll_real == 0 && !self.exited {
            let (cr, cc) = screen.cursor_position();
            let r = Rect::from_min_size(
                pos2(inner.left() + cc as f32 * cw, inner.top() + cr as f32 * ch),
                vec2(cw, ch),
            );
            if self.focused {
                painter.rect_filled(r, Rounding::ZERO, accent.gamma_multiply(0.75));
                if let Some(cell) = screen.cell(cr, cc) {
                    let t = cell.contents();
                    if !t.is_empty() {
                        painter.text(r.min, Align2::LEFT_TOP, t, font.clone(), bg);
                    }
                }
            } else {
                painter.rect_stroke(r, Rounding::ZERO, Stroke::new(1.0_f32, accent));
            }
        }
        if scroll_real > 0 {
            painter.text(
                rect.right_top() + vec2(-10.0, 6.0),
                Align2::RIGHT_TOP,
                format!("↑ historial ({scroll_real} líneas)"),
                FontId::proportional(11.0),
                accent,
            );
        }
        if self.exited {
            painter.text(
                rect.center_bottom() - vec2(0.0, 14.0),
                Align2::CENTER_BOTTOM,
                "El proceso terminó. Usa «Nueva» para abrir otra terminal.",
                FontId::proportional(12.0),
                accent,
            );
        }
        resp
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn ansi(i: u8, dark: bool) -> Color32 {
    // Paleta parecida a la de GNOME Terminal / Ptyxis
    let base: [(u8, u8, u8); 16] = if dark {
        [
            (0x24, 0x1f, 0x31),
            (0xe0, 0x1b, 0x24),
            (0x2e, 0xc2, 0x7e),
            (0xf5, 0xc2, 0x11),
            (0x35, 0x84, 0xe4),
            (0x96, 0x41, 0xd9),
            (0x21, 0x90, 0xa4),
            (0xc0, 0xbf, 0xbc),
            (0x5e, 0x5c, 0x64),
            (0xf6, 0x61, 0x51),
            (0x33, 0xd1, 0x7a),
            (0xf8, 0xe4, 0x5c),
            (0x2a, 0x7b, 0xde),
            (0xc0, 0x61, 0xcb),
            (0x33, 0xc7, 0xde),
            (0xff, 0xff, 0xff),
        ]
    } else {
        [
            (0x24, 0x1f, 0x31),
            (0xc0, 0x1c, 0x28),
            (0x26, 0xa2, 0x69),
            (0xa2, 0x73, 0x04),
            (0x12, 0x48, 0x8b),
            (0x81, 0x3d, 0x9c),
            (0x2a, 0x7b, 0xde),
            (0x9a, 0x99, 0x96),
            (0x5e, 0x5c, 0x64),
            (0xe0, 0x1b, 0x24),
            (0x2e, 0xc2, 0x7e),
            (0xc6, 0x46, 0x00),
            (0x1e, 0x78, 0xe4),
            (0x96, 0x41, 0xd9),
            (0x0a, 0xb9, 0xdc),
            (0x3d, 0x38, 0x46),
        ]
    };
    match i {
        0..=15 => {
            let (r, g, b) = base[i as usize];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let i = i - 16;
            let lv = [0u8, 95, 135, 175, 215, 255];
            Color32::from_rgb(
                lv[(i / 36) as usize],
                lv[((i / 6) % 6) as usize],
                lv[(i % 6) as usize],
            )
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            Color32::from_gray(g)
        }
    }
}

fn color(c: vt100::Color, fg: Color32, bg: Color32, dark: bool, is_fg: bool) -> Color32 {
    match c {
        vt100::Color::Default => {
            if is_fg {
                fg
            } else {
                bg
            }
        }
        vt100::Color::Idx(i) => ansi(i, dark),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}
