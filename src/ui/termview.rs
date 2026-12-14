//! Terminal panel.
use super::theme::{Theme, mix};
use super::widgets::*;
use crate::engine::Engine;
use crate::term::{Term, ordered};
use egui::text::{LayoutJob, TextFormat};
use egui::*;

#[derive(Default)]
pub struct Terms {
    pub tabs: Vec<Term>,
    pub cur: usize,
    count: usize,
    focus: bool,
    pub error: String,
}

impl Terms {
    pub fn open(&mut self, ctx: &Context, shell: &str, args: &[&str], cwd: &str, title: Option<&str>) {
        self.count += 1;
        let title = title.map(String::from).unwrap_or_else(|| format!("Terminal {}", self.count));
        let c = ctx.clone();
        match Term::open(shell, args, cwd, &title, move || c.request_repaint()) {
            Ok(t) => {
                self.tabs.push(t);
                self.cur = self.tabs.len() - 1;
                self.focus = true;
                self.error.clear();
            }
            Err(e) => self.error = format!("Could not open a terminal: {e}"),
        }
    }

    /// Returns true when the panel should close.
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: Option<usize>) -> bool {
        let cwd = si.map(|i| e.sessions[i].cwd.clone()).or_else(|| dirs::home_dir().map(|h| h.to_string_lossy().to_string())).unwrap_or_default();
        if self.tabs.is_empty() && self.error.is_empty() {
            self.open(ui.ctx(), &e.set.shell.clone(), &[], &cwd, None);
        }
        let mut hide = false;
        let mut close = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (n, x) in self.tabs.iter().enumerate() {
                let on = n == self.cur;
                let dead = *x.dead.lock().unwrap();
                let l = if dead { format!("{} (ended)", x.title) } else { x.title.clone() };
                if ui.add(Button::new(txt(l, t, -1.0, if on { t.text } else { t.muted })).fill(if on { t.raised } else { Color32::TRANSPARENT })).clicked() {
                    self.cur = n;
                    self.focus = true;
                }
                if on && icon(ui, t, ic::X, "Close terminal").clicked() {
                    close = Some(n);
                }
            }
            if icon(ui, t, ic::PLUS, "New terminal").clicked() {
                self.open(ui.ctx(), &e.set.shell.clone(), &[], &cwd, None);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, t, ic::CARET_DOWN, "Hide terminal").clicked() {
                    hide = true;
                }
                if let (Some(x), Some(i)) = (self.tabs.get(self.cur), si)
                    && icon(ui, t, ic::CHAT_TEXT, "Add this output to your message").clicked()
                {
                    let o = x.selected_text().unwrap_or_else(|| x.visible_text());
                    let d = &mut e.sessions[i].draft;
                    if !d.is_empty() && !d.ends_with('\n') {
                        d.push('\n');
                    }
                    d.push_str(&format!("```\n{o}\n```\n"));
                }
            });
        });
        if !self.error.is_empty() {
            ui.label(txt(&self.error, t, -1.0, t.bad));
        }
        if let Some(n) = close {
            self.tabs.remove(n);
            self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
            if self.tabs.is_empty() {
                return true;
            }
        }
        let focus = std::mem::take(&mut self.focus);
        if let Some(x) = self.tabs.get_mut(self.cur) {
            grid(ui, t, x, focus);
        }
        hide
    }
}

fn color(c: vt100::Color, t: &Theme, fg: bool) -> Color32 {
    let base: [u32; 16] = if t.dark {
        [0x3A3F4B, 0xE06C75, 0x8BC37A, 0xE0B866, 0x6FA8F0, 0xC58AE0, 0x58B8C4, 0xC8CDD6, 0x6B7382, 0xF08A92, 0xA5D894, 0xF0CC80, 0x8FBEFA, 0xD9A6F0, 0x78D0DB, 0xF2F4F8]
    } else {
        [0x24292F, 0xC0303A, 0x1B7F3B, 0x8A5A00, 0x1F5FBF, 0x8A3FB0, 0x0F7480, 0x57606A, 0x6E7781, 0xD13F48, 0x2A9350, 0xA06B00, 0x3273D6, 0x9C52C2, 0x1A8A97, 0x32383F]
    };
    let rgb = |x: u32| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8);
    match c {
        vt100::Color::Default => if fg { t.text } else { Color32::TRANSPARENT },
        vt100::Color::Idx(i) if i < 16 => rgb(base[i as usize]),
        vt100::Color::Idx(i) if i < 232 => {
            let i = i - 16;
            let s = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            Color32::from_rgb(s(i / 36), s(i / 6 % 6), s(i % 6))
        }
        vt100::Color::Idx(i) => Color32::from_gray(8 + (i - 232) * 10),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

fn grid(ui: &mut Ui, t: &Theme, x: &mut Term, focus: bool) {
    let font = t.mono();
    let (cw, ch) = ui.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font).ceil() + 1.0));
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let inner = rect.shrink2(vec2(6.0, 4.0));
    let cols = (inner.width() / cw).floor().clamp(10.0, 500.0) as u16;
    let rows = (inner.height() / ch).floor().clamp(2.0, 300.0) as u16;
    if let Some(delay) = x.resize(rows, cols) {
        ui.ctx().request_repaint_after(delay);
    }
    let rows = rows.min(x.size.0);
    let cols = cols.min(x.size.1);
    if resp.clicked() || resp.drag_started() || focus {
        resp.request_focus();
    }
    let has = resp.has_focus();
    if has {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    }
    let cell = |p: Pos2| {
        let q = p - inner.min;
        (((q.y / ch).max(0.0) as u16).min(rows - 1), ((q.x / cw).max(0.0) as u16).min(cols - 1))
    };
    if resp.drag_started()
        && let Some(p) = resp.interact_pointer_pos()
    {
        x.sel = Some((cell(p), cell(p)));
    } else if resp.dragged()
        && let (Some(p), Some(s)) = (resp.interact_pointer_pos(), &mut x.sel)
    {
        s.1 = cell(p);
    } else if resp.clicked() {
        x.sel = None;
    }
    if resp.hovered() {
        let dy = ui.input(|i| i.smooth_scroll_delta().y);
        if dy.abs() > 0.5 {
            let lines = (dy / ch).round() as i64;
            let lines = if lines == 0 { dy.signum() as i64 } else { lines };
            x.scroll = (x.scroll as i64 + lines).max(0) as usize;
        }
    }
    let app_cursor = {
        let mut p = x.parser.lock().unwrap();
        p.screen_mut().set_scrollback(x.scroll);
        x.scroll = p.screen().scrollback();
        p.screen().application_cursor()
    };
    if has {
        keys(ui, x, app_cursor);
    }
    ui.painter().rect_filled(rect, 0.0, t.panel);
    let painter = ui.painter_at(rect);
    let p = x.parser.lock().unwrap();
    let scr = p.screen();
    let sel = x.sel.map(ordered);
    for r in 0..rows {
        let y = inner.top() + r as f32 * ch;
        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY;
        let mut run = String::new();
        let mut run_fg = t.text;
        let mut run_start = 0u16;
        // Same-coloured neighbours share one layout run, which keeps a full screen cheap.
        let flush = |run: &mut String, start: u16, fg: Color32, painter: &Painter| {
            if !run.trim().is_empty() {
                let mut j = LayoutJob::single_section(run.clone(), TextFormat::simple(font.clone(), fg));
                j.wrap.max_width = f32::INFINITY;
                let g = painter.layout_job(j);
                painter.galley(pos2(inner.left() + start as f32 * cw, y), g, fg);
            }
            run.clear();
        };
        for c in 0..cols {
            let Some(cell) = scr.cell(r, c) else { continue };
            let (mut fg, mut bg) = (color(cell.fgcolor(), t, true), color(cell.bgcolor(), t, false));
            if cell.inverse() {
                let b = if bg == Color32::TRANSPARENT { t.panel } else { bg };
                (fg, bg) = (b, fg);
            }
            if cell.dim() {
                fg = mix(fg, t.panel, 0.4);
            }
            let cr = Rect::from_min_size(pos2(inner.left() + c as f32 * cw, y), vec2(cw + 0.5, ch));
            if bg != Color32::TRANSPARENT {
                painter.rect_filled(cr, 0.0, bg);
            }
            if sel.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b) {
                painter.rect_filled(cr, 0.0, ui.visuals().selection.bg_fill);
            }
            if cell.is_wide_continuation() {
                continue;
            }
            let s = cell.contents();
            let plain = s.is_ascii();
            if fg != run_fg || !plain {
                flush(&mut run, run_start, run_fg, &painter);
                run_fg = fg;
                run_start = c;
            }
            if plain {
                if run.is_empty() {
                    run_start = c;
                }
                run.push_str(if s.is_empty() { " " } else { s });
            } else {
                // Fallback glyphs may have another width, so each is placed on its own.
                painter.text(pos2(inner.left() + c as f32 * cw, y), Align2::LEFT_TOP, s, font.clone(), fg);
                run_start = c + 1;
            }
        }
        flush(&mut run, run_start, run_fg, &painter);
    }
    if !scr.hide_cursor() && x.scroll == 0 {
        let (r, c) = scr.cursor_position();
        let cr = Rect::from_min_size(pos2(inner.left() + c as f32 * cw, inner.top() + r as f32 * ch), vec2(cw, ch));
        if has {
            painter.rect_filled(cr, 1.0, t.accent.gamma_multiply(0.75));
            if let Some(cell) = scr.cell(r, c) {
                painter.text(cr.min, Align2::LEFT_TOP, cell.contents(), font.clone(), t.on(t.accent));
            }
        } else {
            painter.rect_stroke(cr, 1.0, Stroke::new(1.0, t.muted), StrokeKind::Inside);
        }
    }
}

fn keys(ui: &Ui, x: &mut Term, app: bool) {
    let evs = ui.input(|i| i.events.clone());
    for ev in evs {
        match ev {
            Event::Text(s) => {
                x.sel = None;
                x.write(s.as_bytes());
            }
            Event::Paste(s) => x.paste(&s),
            // Ctrl+C copies a selection, and otherwise interrupts.
            Event::Copy => match x.selected_text() {
                Some(s) => {
                    ui.ctx().copy_text(s);
                    x.sel = None;
                }
                None => x.write(b"\x03"),
            },
            Event::Cut => x.write(b"\x18"),
            Event::Key { key, pressed: true, modifiers, .. } => {
                let arrow = |c: char| -> Vec<u8> {
                    if modifiers.ctrl { format!("\x1b[1;5{c}").into_bytes() } else if app { format!("\x1bO{c}").into_bytes() } else { format!("\x1b[{c}").into_bytes() }
                };
                let b: Vec<u8> = match key {
                    Key::Enter => b"\r".to_vec(),
                    Key::Backspace if modifiers.ctrl => b"\x17".to_vec(),
                    Key::Backspace => b"\x7f".to_vec(),
                    Key::Tab if modifiers.shift => b"\x1b[Z".to_vec(),
                    Key::Tab => b"\t".to_vec(),
                    Key::Escape => b"\x1b".to_vec(),
                    Key::ArrowUp => arrow('A'),
                    Key::ArrowDown => arrow('B'),
                    Key::ArrowRight => arrow('C'),
                    Key::ArrowLeft => arrow('D'),
                    Key::Home => b"\x1b[H".to_vec(),
                    Key::End => b"\x1b[F".to_vec(),
                    Key::PageUp => b"\x1b[5~".to_vec(),
                    Key::PageDown => b"\x1b[6~".to_vec(),
                    Key::Delete => b"\x1b[3~".to_vec(),
                    Key::Insert => b"\x1b[2~".to_vec(),
                    k if modifiers.ctrl && !modifiers.alt && !modifiers.shift => {
                        let n = k.name();
                        match n.as_bytes() {
                            [c @ b'A'..=b'Z'] if !matches!(c, b'C' | b'V' | b'X') => vec![c - b'A' + 1],
                            _ => continue,
                        }
                    }
                    _ => continue,
                };
                x.write(&b);
            }
            _ => {}
        }
    }
}
