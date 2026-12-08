//! Atajos de teclado y arrastrar y soltar.

use super::*;
use crate::online::{self};
use crate::ops::{self, TransferMode};
use crate::pane::ViewMode;
use eframe::egui::{self, FontId, Id, Key, Rounding, Stroke, vec2};
use std::path::{Path, PathBuf};

impl ExploraApp {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let typing = ctx.wants_keyboard_input();
        let (events, m) = ctx.input(|i| (i.events.clone(), i.modifiers));
        let pressed = |k: Key| {
            events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { key, pressed: true, .. } if *key == k))
        };
        let ai = self.active_index();

        // Terminal integrada: F12 (o Ctrl+`) la muestra u oculta; con foco, el teclado es suyo
        if pressed(Key::F12) || (m.ctrl && pressed(Key::Backtick)) {
            self.toggle_terminal(ctx);
            return;
        }
        if self.term_open && self.term.as_ref().map(|t| t.focused).unwrap_or(false) {
            return;
        }

        // Atajos que funcionan incluso escribiendo
        if m.command && pressed(Key::T) {
            let p = self.pane().path.clone();
            actions.push(Action::NewTab(p));
        }
        if m.command && pressed(Key::W) {
            self.close_tab(self.active_tab);
            return;
        }
        if m.command && pressed(Key::Tab) {
            let n = self.tabs.len();
            self.active_tab = if m.shift {
                (self.active_tab + n - 1) % n
            } else {
                (self.active_tab + 1) % n
            };
        }
        if m.command && pressed(Key::L) {
            self.focus_address = Some(ai);
        }
        if m.command && pressed(Key::F) {
            self.focus_search = Some(ai);
        }
        if typing {
            return;
        }

        let paste_text = events.iter().find_map(|e| {
            if let egui::Event::Paste(t) = e {
                Some(t.clone())
            } else {
                None
            }
        });
        let copy_ev =
            events.iter().any(|e| matches!(e, egui::Event::Copy)) || (m.command && pressed(Key::C));
        let cut_ev =
            events.iter().any(|e| matches!(e, egui::Event::Cut)) || (m.command && pressed(Key::X));
        let paste_ev = paste_text.is_some() || (m.command && pressed(Key::V));

        let sel = self.pane().selected_paths();
        let here = self.pane().path.clone();
        let searching = self.pane().searching_mode;

        if copy_ev && !sel.is_empty() {
            actions.push(Action::Copy(sel.clone()));
        }
        if cut_ev && !sel.is_empty() {
            actions.push(Action::Cut(sel.clone()));
        }
        if paste_ev && !searching {
            // Archivos copiados en otro gestor: en Windows vienen en el formato del Explorador;
            // en Linux, como texto con el formato de Nautilus
            let external = if crate::sys::IS_WINDOWS {
                crate::sys::clipboard_files()
            } else {
                paste_text.as_deref().map(ops::parse_clipboard_paths)
            };
            if let Some((paths, cut)) = external {
                let internal_same = self
                    .clip
                    .as_ref()
                    .map(|(v, _)| {
                        let a: std::collections::HashSet<_> = v.iter().collect();
                        let b: std::collections::HashSet<_> = paths.iter().collect();
                        a == b
                    })
                    .unwrap_or(false);
                if !paths.is_empty() && !internal_same {
                    self.clip = Some((
                        paths,
                        if cut {
                            TransferMode::Move
                        } else {
                            TransferMode::Copy
                        },
                    ));
                }
            }
            actions.push(Action::Paste(here.clone()));
        }
        if m.command && pressed(Key::Z) {
            actions.push(Action::Undo);
        }
        if m.command && pressed(Key::A) {
            self.pane().select_all();
        }
        if m.command && pressed(Key::I) {
            self.pane().invert_selection();
        }
        if pressed(Key::Delete) && !sel.is_empty() {
            if self.pane().is_trash() || m.shift {
                actions.push(Action::Delete(sel.clone()));
            } else {
                actions.push(Action::Trash(sel.clone()));
            }
        }
        if pressed(Key::F2) {
            if sel.len() == 1 {
                let name = sel[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let name = if online::needs_display_names(&sel[0]) {
                    online::real_name(&sel[0])
                } else {
                    name
                };
                self.pane().renaming = Some((sel[0].clone(), name, true));
            } else if sel.len() > 1 {
                actions.push(Action::Bulk(sel.clone()));
            }
        }
        if pressed(Key::F5) {
            actions.push(Action::Refresh);
        }
        if pressed(Key::F3) {
            self.cfg.dual = !self.cfg.dual;
            self.cfg_dirty = true;
        }
        if pressed(Key::F4) || (m.command && m.alt && pressed(Key::T)) {
            actions.push(Action::Terminal(here.clone()));
        }
        if m.command && m.shift && pressed(Key::N) {
            actions.push(Action::NewFolder(here.clone()));
        }
        if m.command && pressed(Key::H) {
            self.cfg.show_hidden = !self.cfg.show_hidden;
            self.cfg_dirty = true;
        }
        if m.command && pressed(Key::Num1) {
            self.pane().view = ViewMode::Detalles;
        }
        if m.command && pressed(Key::Num2) {
            self.pane().view = ViewMode::Iconos;
        }
        if m.alt && pressed(Key::ArrowLeft) {
            self.pane().go_back();
            return;
        }
        if m.alt && pressed(Key::ArrowRight) {
            self.pane().go_forward();
            return;
        }
        if (m.alt && pressed(Key::ArrowUp)) || pressed(Key::Backspace) {
            self.pane().go_up();
            return;
        }
        if m.alt && pressed(Key::Enter) && !sel.is_empty() {
            actions.push(Action::Props(sel.clone()));
            return;
        }
        if pressed(Key::Enter) {
            if sel.len() == 1 {
                actions.push(Action::Open(ai, sel[0].clone()));
            } else {
                for p in sel.iter().filter(|p| p.is_file()) {
                    actions.push(Action::Open(ai, p.clone()));
                }
            }
        }
        if pressed(Key::Escape) {
            let p = self.pane();
            if p.searching_mode || !p.filter.is_empty() {
                p.filter.clear();
                p.stop_search();
                p.dirty = true;
            } else {
                p.selected.clear();
            }
            self.drag = None;
        }
        if self.cfg.dual && pressed(Key::Tab) && !m.command {
            let t = self.tab();
            t.active = 1 - t.active;
        }

        // Moverse con las flechas
        let icons = self.pane().view == ViewMode::Iconos;
        let cols = self.pane().grid_cols.max(1) as isize;
        let step_v = if icons { cols } else { 1 };
        let page = 15;
        let s = m.shift;
        if !m.alt {
            if pressed(Key::ArrowDown) {
                self.pane().move_cursor(step_v, s);
            }
            if pressed(Key::ArrowUp) {
                self.pane().move_cursor(-step_v, s);
            }
            if icons && pressed(Key::ArrowRight) {
                self.pane().move_cursor(1, s);
            }
            if icons && pressed(Key::ArrowLeft) {
                self.pane().move_cursor(-1, s);
            }
            if pressed(Key::PageDown) {
                self.pane().move_cursor(page, s);
            }
            if pressed(Key::PageUp) {
                self.pane().move_cursor(-page, s);
            }
            if pressed(Key::Home) {
                self.pane().move_cursor(-1_000_000, s);
            }
            if pressed(Key::End) {
                self.pane().move_cursor(1_000_000, s);
            }
        }

        // Escribir una letra salta al primer archivo que empieza así
        if !m.command
            && !m.alt
            && let Some(txt) = events.iter().find_map(|e| {
                if let egui::Event::Text(t) = e {
                    Some(t.clone())
                } else {
                    None
                }
            })
        {
            let t = txt.to_lowercase();
            if !t.trim().is_empty() {
                let p = self.pane();
                let start = p.cursor.map(|c| c + 1).unwrap_or(0);
                let n = p.order.len();
                for k in 0..n {
                    let pos = (start + k) % n;
                    if p.source()[p.order[pos]].name.to_lowercase().starts_with(&t) {
                        p.click_item(pos, false, false);
                        p.scroll_to_row = p.row_of_order(pos);
                        break;
                    }
                }
            }
        }
    }

    pub(super) fn handle_external_drop(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            let dest = self.pane().path.clone();
            actions.push(Action::Transfer(dropped, dest, TransferMode::Copy));
        }
    }

    pub(super) fn close_tab(&mut self, i: usize) {
        if self.tabs.len() == 1 {
            return;
        }
        self.tabs.remove(i);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if self.active_tab > i {
            self.active_tab -= 1;
        }
    }
}

// ================================================================ arrastrar y soltar

impl ExploraApp {
    pub(super) fn handle_drag(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(drag) = &self.drag else { return };
        let (released, pos, m) =
            ctx.input(|i| (i.pointer.any_released(), i.pointer.hover_pos(), i.modifiers));
        let target = self.drop_target.clone();
        let src_parent = drag
            .paths
            .first()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());

        let mode_for = |dest: &Path| -> TransferMode {
            if m.ctrl {
                return TransferMode::Copy;
            }
            if m.shift {
                return TransferMode::Move;
            }
            let d1 = drag.paths.first().and_then(|p| {
                std::fs::metadata(p)
                    .ok()
                    .map(|x| crate::sys::device_id(&x, p))
            });
            let d2 = std::fs::metadata(dest)
                .ok()
                .map(|x| crate::sys::device_id(&x, dest));
            if d1.is_some() && d1 == d2 {
                TransferMode::Move
            } else {
                TransferMode::Copy
            }
        };

        if let Some(pos) = pos {
            let n = drag.paths.len();
            let what = if n == 1 {
                drag.paths[0]
                    .file_name()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                format!("{n} elementos")
            };
            let hint = match &target {
                Some(t) if Some(t) != src_parent.as_ref() => {
                    let verb = if mode_for(t) == TransferMode::Move {
                        "Mover a"
                    } else {
                        "Copiar a"
                    };
                    format!(
                        "{verb} {}",
                        t.file_name()
                            .map(|x| x.to_string_lossy().to_string())
                            .unwrap_or("/".into())
                    )
                }
                _ => String::new(),
            };
            let painter =
                ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("drag")));
            let text = if hint.is_empty() {
                format!("📄 {what}")
            } else {
                format!("📄 {what}\n{hint}")
            };
            let galley =
                painter.layout_no_wrap(text, FontId::proportional(13.0), self.pal.header_text);
            let r =
                egui::Rect::from_min_size(pos + vec2(14.0, 14.0), galley.size() + vec2(16.0, 10.0));
            painter.rect(
                r,
                Rounding::same(6.0),
                ctx.style().visuals.window_fill,
                Stroke::new(1.0_f32, self.pal.accent),
            );
            painter.galley(r.min + vec2(8.0, 5.0), galley, self.pal.header_text);
        }

        if released {
            if let Some(t) = target {
                let valid =
                    Some(&t) != src_parent.as_ref() && !drag.paths.iter().any(|p| t.starts_with(p));
                if valid {
                    let mode = mode_for(&t);
                    actions.push(Action::Transfer(drag.paths.clone(), t, mode));
                }
            }
            self.drag = None;
        }
    }

    pub(super) fn start_drag(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.drag = Some(DragState { paths });
        }
    }
}
