//! Markdown to native text. Parsed once per message revision and cached by the chat view.
use super::theme::{Theme, bold};
use super::widgets::{ic, icon};
use egui::text::{LayoutJob, TextFormat};
use egui::*;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}
#[derive(Clone, Debug)]
pub enum Block {
    Para(Vec<Span>),
    Head(u8, Vec<Span>),
    Code(String, String),
    Item { depth: usize, marker: String, blocks: Vec<Block> },
    Quote(Vec<Block>),
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
}

pub fn parse(src: &str) -> Vec<Block> {
    let mut p = Parser::new_ext(src, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS);
    blocks(&mut p, 0)
}

fn blocks<'a>(p: &mut impl Iterator<Item = Event<'a>>, depth: usize) -> Vec<Block> {
    let mut out = vec![];
    let mut spans: Vec<Span> = vec![];
    let mut st = Span::default();
    let (mut b, mut i, mut s) = (0, 0, 0);
    let flush = |spans: &mut Vec<Span>, out: &mut Vec<Block>| {
        if !spans.is_empty() {
            out.push(Block::Para(std::mem::take(spans)));
        }
    };
    while let Some(e) = p.next() {
        match e {
            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => flush(&mut spans, &mut out),
            Event::Start(Tag::Heading { .. }) => flush(&mut spans, &mut out),
            Event::End(TagEnd::Heading(l)) => {
                let n = match l {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    _ => 4,
                };
                out.push(Block::Head(n, std::mem::take(&mut spans)));
            }
            Event::Start(Tag::CodeBlock(k)) => {
                flush(&mut spans, &mut out);
                let lang = match k {
                    CodeBlockKind::Fenced(l) => l.split([' ', ',']).next().unwrap_or("").to_string(),
                    _ => String::new(),
                };
                let mut code = String::new();
                for e in p.by_ref() {
                    match e {
                        Event::Text(t) => code.push_str(&t),
                        Event::End(TagEnd::CodeBlock) => break,
                        _ => {}
                    }
                }
                out.push(Block::Code(lang, code.trim_end_matches('\n').to_string()));
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut spans, &mut out);
                let mut n = start;
                while let Some(e) = p.next() {
                    match e {
                        Event::Start(Tag::Item) => {
                            let marker = match &mut n {
                                Some(k) => {
                                    *k += 1;
                                    format!("{}.", *k - 1)
                                }
                                None => "•".into(),
                            };
                            let bl = blocks(p, depth + 1);
                            out.push(Block::Item { depth, marker, blocks: bl });
                        }
                        Event::End(TagEnd::List(_)) => break,
                        _ => {}
                    }
                }
            }
            Event::End(TagEnd::Item) | Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut spans, &mut out);
                return out;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut spans, &mut out);
                let q = blocks(p, depth);
                out.push(Block::Quote(q));
            }
            Event::Start(Tag::Table(_)) => {
                flush(&mut spans, &mut out);
                let (mut rows, mut row, mut cell) = (vec![], vec![], vec![]);
                let mut cs = Span::default();
                for e in p.by_ref() {
                    match e {
                        Event::End(TagEnd::Table) => break,
                        Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut cell)),
                        Event::End(TagEnd::TableRow) | Event::End(TagEnd::TableHead) => rows.push(std::mem::take(&mut row)),
                        Event::Text(t) => cell.push(Span { text: t.to_string(), ..cs.clone() }),
                        Event::Code(t) => cell.push(Span { text: t.to_string(), code: true, ..cs.clone() }),
                        Event::Start(Tag::Strong) => cs.bold = true,
                        Event::End(TagEnd::Strong) => cs.bold = false,
                        Event::Start(Tag::Link { dest_url, .. }) => cs.link = Some(dest_url.to_string()),
                        Event::End(TagEnd::Link) => cs.link = None,
                        _ => {}
                    }
                }
                out.push(Block::Table(rows));
            }
            Event::Rule => out.push(Block::Rule),
            Event::Start(Tag::Strong) => {
                b += 1;
                st.bold = true;
            }
            Event::End(TagEnd::Strong) => {
                b -= 1;
                st.bold = b > 0;
            }
            Event::Start(Tag::Emphasis) => {
                i += 1;
                st.italic = true;
            }
            Event::End(TagEnd::Emphasis) => {
                i -= 1;
                st.italic = i > 0;
            }
            Event::Start(Tag::Strikethrough) => {
                s += 1;
                st.strike = true;
            }
            Event::End(TagEnd::Strikethrough) => {
                s -= 1;
                st.strike = s > 0;
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => st.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link | TagEnd::Image) => st.link = None,
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => spans.push(Span { text: t.to_string(), ..st.clone() }),
            Event::Code(t) => spans.push(Span { text: t.to_string(), code: true, ..st.clone() }),
            // Chat replies use single line breaks on purpose, so keep them.
            Event::SoftBreak | Event::HardBreak => spans.push(Span { text: "\n".into(), ..st.clone() }),
            Event::TaskListMarker(on) => spans.push(Span { text: if on { "☑ " } else { "☐ " }.into(), ..st.clone() }),
            _ => {}
        }
    }
    flush(&mut spans, &mut out);
    out
}

fn job(spans: &[Span], t: &Theme, d: f32, all_bold: bool, col: Color32) -> LayoutJob {
    let mut j = LayoutJob::default();
    for s in spans {
        let font = if s.code {
            FontId::new((t.size + d - 1.0).min(t.code_size + d + 1.0), FontFamily::Monospace)
        } else if s.bold || all_bold {
            FontId::new(t.size + d, bold())
        } else {
            t.f(d)
        };
        let mut f = TextFormat { font_id: font, color: if s.link.is_some() { t.link } else { col }, italics: s.italic, ..Default::default() };
        if d == 0.0 {
            f.line_height = Some((t.size * 1.5).round());
        }
        if s.code {
            f.background = t.inline_code;
            f.expand_bg = 2.0;
            f.color = t.code_ink;
        }
        if s.strike {
            f.strikethrough = Stroke::new(1.0, col);
        }
        if s.link.is_some() {
            f.underline = Stroke::new(1.0, t.accent.gamma_multiply(0.5));
        }
        j.append(&s.text, 0.0, f);
    }
    j
}

/// What the reader clicked.
pub enum Click {
    Link(String),
}

fn text(ui: &mut Ui, spans: &[Span], j: LayoutJob, click: &mut Option<Click>) {
    if spans.iter().all(|s| s.link.is_none()) {
        ui.add(Label::new(j).wrap().selectable(true));
        return;
    }
    let (pos, g, resp) = Label::new(j).wrap().selectable(false).sense(Sense::click()).layout_in_ui(ui);
    ui.painter().galley(pos, g.clone(), ui.visuals().text_color());
    let hit = resp.hover_pos().and_then(|p| {
        let mut n = usize::from(g.cursor_from_pos(p - pos).index);
        for s in spans {
            let len = s.text.chars().count();
            if n < len {
                return s.link.clone();
            }
            n -= len;
        }
        None
    });
    if let Some(l) = hit {
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&l);
        if resp.clicked() {
            *click = Some(Click::Link(l));
        }
    } else {
        resp.on_hover_cursor(CursorIcon::Text);
    }
}

// Track a bounded suffix, never a second copy of a streaming response.
#[derive(Clone, Default)]
struct Reveal {
    len: usize,
    suffix: Vec<u8>,
    /// Where each batch starts, when it began and how long its wave takes to cross it.
    batches: std::collections::VecDeque<(usize, f64, f64)>,
}

impl Reveal {
    /// With `wave`, words appear one after another at reading rhythm, however unevenly
    /// the provider sends them. Without it each batch brightens as a whole.
    fn apply(&mut self, job: &mut LayoutJob, now: f64, duration: f64, wave: bool) -> bool {
        let text = &job.text;
        if self.len != text.len() {
            let fresh = wave && self.len == 0 && text.len() <= 160;
            if (self.len > 0 || fresh) && text.len() > self.len && text.is_char_boundary(self.len)
                && text.as_bytes()[..self.len].ends_with(&self.suffix) {
                let (begin, span) = if wave {
                    // Queue behind the previous batch, but never fall far behind the reply.
                    let queued = self.batches.back().map_or(now, |&(_, start, span)| (start + span).clamp(now, now + 0.35));
                    (queued, ((text.len() - self.len) as f64 * 0.007).min(0.55))
                } else { (now, 0.) };
                self.batches.push_back((self.len, begin, span));
                if self.batches.len() > 24 { self.batches.pop_front(); }
            } else {
                self.batches.clear();
            }
            self.len = text.len();
            self.suffix = text.as_bytes()[self.len.saturating_sub(32)..].to_vec();
        }
        while self.batches.front().is_some_and(|&(_, start, span)| now - start - span >= duration) {
            self.batches.pop_front();
        }
        if self.batches.is_empty() { return false; }
        // Keep the entire message selectable. Only the newest runs change ink.
        let mut pieces = vec![];
        for (i, &(start, begin, span)) in self.batches.iter().enumerate() {
            pieces.push((start, begin));
            if span > 0. {
                let end = self.batches.get(i + 1).map_or(self.len, |b| b.0);
                let mut gap = false;
                for (at, c) in job.text[start..end].char_indices() {
                    if gap && !c.is_whitespace() { pieces.push((start + at, begin + span * at as f64 / (end - start) as f64)); }
                    gap = c.is_whitespace();
                }
            }
        }
        let floor = if wave { 0. } else { 0.65 };
        for (i, &(start, time)) in pieces.iter().enumerate().rev() {
            if now - time >= duration { continue; }
            let amount = emath::easing::cubic_out(((now - time) / duration).clamp(0.,1.) as f32);
            let start = egui::text::ByteIndex(start);
            let at = job.sections.partition_point(|s| s.byte_range.end <= start);
            if at < job.sections.len() && job.sections[at].byte_range.start < start {
                let mut tail = job.sections[at].clone();
                tail.leading_space = 0.;
                tail.byte_range.start = start;
                job.sections[at].byte_range.end = start;
                job.sections.insert(at + 1, tail);
            }
            let end = egui::text::ByteIndex(pieces.get(i + 1).map_or(self.len, |b| b.0));
            for section in job.sections[at..].iter_mut().take_while(|s| s.byte_range.start < end) {
                if section.byte_range.start >= start {
                    section.format.color = section.format.color.gamma_multiply(floor + (1. - floor) * amount);
                }
            }
        }
        true
    }
}

pub fn show(ui: &mut Ui, t: &Theme, bl: &[Block], col: Color32) -> Option<Click> {
    show_reply(ui, t, bl, col, false)
}

pub(super) fn show_reply(ui: &mut Ui, t: &Theme, bl: &[Block], col: Color32, streaming: bool) -> Option<Click> {
    let mut click = None;
    ui.spacing_mut().item_spacing.y = 8.0;
    for (n, b) in bl.iter().enumerate() {
        match b {
            Block::Para(s) => {
                let mut j = job(s, t, 0.0, false, col);
                let id = ui.scope_id().with(("reveal", n));
                // A paragraph that is no longer the last one still finishes its wave.
                let unfinished = || t.anim && ui.data(|d| d.get_temp::<Reveal>(id)).is_some_and(|r| !r.batches.is_empty());
                if ui.cursor().top() <= ui.clip_rect().bottom() && (streaming && n + 1 == bl.len() || unfinished()) {
                    let now = ui.input(|i| i.time);
                    if ui.data_mut(|d| d.get_temp_mut_or_default::<Reveal>(id).apply(&mut j, now, t.duration as f64 * 1.7, true)) {
                        ui.ctx().request_repaint();
                    }
                }
                text(ui, s, j, &mut click);
            }
            Block::Head(l, s) => {
                if n > 0 {
                    ui.add_space(4.0);
                }
                let d = [5.0, 3.5, 2.0, 0.5][(*l as usize - 1).min(3)];
                text(ui, s, job(s, t, d, true, col), &mut click);
            }
            // A flowchart is drawn, not shown as code.
            Block::Code(lang, c) if lang == "mermaid" && crate::diagram::Diagram::from_mermaid(c).is_some() => {
                let d = crate::diagram::Diagram::from_mermaid(c).unwrap();
                Frame::new().fill(t.panel).corner_radius(t.r()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    crate::diagram::show(ui, t, &d);
                })
                .response
                .on_hover_text("A diagram. Right-click the reply to copy its source");
            }
            Block::Code(lang, c) if lang == "svg" && svg_picture(ui, c).is_some() => {
                let tex = svg_picture(ui, c).unwrap();
                let size = tex.size_vec2() / 2.0;
                let scale = (ui.available_width() / size.x).min(1.0);
                ui.add(Image::new((tex.id(), size * scale)).corner_radius(t.r_small()));
            }
            Block::Code(lang, c) => code(ui, t, lang, c),
            Block::Item { depth, marker, blocks } => {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(if *depth > 0 { 4. } else { 0. });
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, t.size * 1.5), Sense::hover());
                    ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, marker, t.f(-0.5), t.muted);
                    ui.vertical(|ui| {
                        if let Some(c) = show_reply(ui, t, blocks, col, streaming && n + 1 == bl.len()) {
                            click = Some(c);
                        }
                    });
                });
                if !matches!(bl.get(n + 1), Some(Block::Item { .. })) {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                }
            }
            Block::Quote(q) => {
                let r = ui
                    .horizontal_top(|ui| {
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            if let Some(c) = show_reply(ui, t, q, t.muted, streaming && n + 1 == bl.len()) {
                                click = Some(c);
                            }
                        });
                    })
                    .response
                    .rect;
                ui.painter().vline(r.left() + 3.0, r.y_range(), Stroke::new(2.0, t.line));
            }
            Block::Table(rows) => table(ui, t, rows, col, &mut click),
            Block::Rule => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, t.line));
            }
        }
    }
    click
}

fn table(ui: &mut Ui, t: &Theme, rows: &[Vec<Vec<Span>>], col: Color32, click: &mut Option<Click>) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return;
    }
    let gap = 16.0;
    let available = ui.available_width();
    let budget = available - gap * (cols - 1) as f32;
    let mut widths = vec![0.0f32; cols];
    for (i, row) in rows.iter().enumerate() {
        for (w, cell) in widths.iter_mut().zip(row) {
            let j = job(cell, t, -0.5, i == 0, col);
            let natural = ui.fonts_mut(|f| f.layout_job(j)).size().x.ceil();
            *w = w.max(natural.min(available)).max(24.0);
        }
    }
    // Short columns keep their natural width. Longer ones share the remainder.
    let min = t.size * 6.0;
    let required: f32 = widths.iter().map(|w| w.min(min)).sum();
    let stacked = required > budget;
    let extra = widths.iter().sum::<f32>() - required;
    if !stacked && extra > 0.0 {
        let share = ((budget - required) / extra).min(1.0);
        for w in &mut widths {
            *w = (w.min(min) + (*w - min).max(0.0) * share).floor();
        }
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 4.0);
        for (i, row) in rows.iter().enumerate() {
            if stacked && i == 0 && rows.len() > 1 {
                continue;
            }
            if stacked {
                // On a narrow pane repeat the headings beside each record.
                for (k, cell) in row.iter().enumerate() {
                    let mut pair = if i > 0 { rows[0].get(k).cloned().unwrap_or_default() } else { vec![] };
                    for span in &mut pair {
                        span.bold = true;
                    }
                    if !pair.is_empty() {
                        pair.push(Span { text: "   ".into(), ..Default::default() });
                    }
                    pair.extend_from_slice(cell);
                    text(ui, &pair, job(&pair, t, -0.5, i == 0, col), click);
                }
            } else {
                ui.horizontal_top(|ui| {
                    for (&w, cell) in widths.iter().zip(row) {
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            text(ui, cell, job(cell, t, -0.5, i == 0, col), click);
                        });
                    }
                });
            }
            let line = if i == 0 { t.muted.gamma_multiply(0.6) } else { t.line };
            let (rect, _) = ui.allocate_exact_size(vec2(available, 1.0), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, line));
        }
    });
    ui.add_space(4.0);
}

pub fn code(ui: &mut Ui, t: &Theme, lang: &str, c: &str) {
    Frame::new().fill(t.code_block).stroke(Stroke::new(t.border, t.line)).corner_radius(t.r()).inner_margin(Margin { left: 12, right: 4, top: 4, bottom: 8 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
            if icon(ui, t, ic::COPY, "Copy code").clicked() {
                ui.ctx().copy_text(c.to_string());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = if lang.is_empty() { "text" } else { lang };
                ui.add(Label::new(RichText::new(title).font(t.f(-2.5)).color(t.muted)).truncate());
            });
        });
        ui.add(Label::new(highlight(ui, t, lang, c)).wrap().selectable(true));
    });
}

fn syn() -> &'static (SyntaxSet, ThemeSet) {
    static S: OnceLock<(SyntaxSet, ThemeSet)> = OnceLock::new();
    S.get_or_init(|| (SyntaxSet::load_defaults_newlines(), ThemeSet::load_defaults()))
}

#[derive(Default)]
struct Hl;
impl egui::cache::ComputerMut<(&str, &str, u64), LayoutJob> for Hl {
    fn compute(&mut self, (lang, code, key): (&str, &str, u64)) -> LayoutJob {
        let size = (key & 0xffff) as f32 / 8.0;
        let (ss, ts) = syn();
        // Near relatives for languages the bundled grammar set does not have.
        let lang = match lang.to_ascii_lowercase().as_str() {
            "ts" | "tsx" | "jsx" | "typescript" | "mjs" => "js".to_string(),
            "toml" | "ini" | "cfg" => "yaml".into(),
            "kt" | "kotlin" | "swift" => "java".into(),
            "zig" => "c".into(),
            "powershell" | "ps1" | "pwsh" | "shell" | "console" => "sh".into(),
            "vue" | "svelte" => "html".into(),
            "csproj" | "xaml" | "svg" => "xml".into(),
            x => x.into(),
        };
        let font = FontId::new(size, FontFamily::Monospace);
        let sx = ss.find_syntax_by_token(&lang).unwrap_or_else(|| ss.find_syntax_plain_text());
        let th = ts.themes.values().nth((key >> 16).saturating_sub(1) as usize).filter(|_|key>>16 != 0).unwrap_or(&ts.themes["base16-ocean.dark"]);
        let mut h = HighlightLines::new(sx, th);
        let mut j = LayoutJob::default();
        let base = Color32::from_rgb(205, 211, 220);
        for line in code.split_inclusive('\n') {
            // Very long lines are usually minified data; colouring them is slow and useless.
            match (line.len() < 2000).then(|| h.highlight_line(line, ss)) {
                Some(Ok(parts)) => {
                    for (s, p) in parts {
                        let f = s.foreground;
                        let ink = if key >> 16 == 254 {
                            // Map base16 Ocean literals, functions and comments to Resend.
                            match [f.r, f.g, f.b] {
                                [163,190,140] | [208,135,112] | [143,161,179] => Color32::from_rgb(146,129,247),
                                [101,115,126] => Color32::from_rgb(161,164,165),
                                _ => Color32::from_gray(240),
                            }
                        } else if key >> 16 == 253 {
                            // Halo reads code by brightness: names shine, comments step back.
                            Color32::from_gray(match [f.r, f.g, f.b] {
                                [101,115,126] => 126,
                                [180,142,173] => 158,
                                [163,190,140] => 184,
                                [143,161,179] => 255,
                                [235,203,139] | [208,135,112] => 236,
                                _ => 212,
                            })
                        } else { Color32::from_rgb(f.r, f.g, f.b) };
                        j.append(p, 0.0, TextFormat::simple(font.clone(), ink));
                    }
                }
                _ => j.append(line, 0.0, TextFormat::simple(font.clone(), base)),
            }
        }
        j.wrap.max_width = f32::INFINITY;
        j
    }
}
pub(super) fn syntax_names() -> impl Iterator<Item=&'static String> { syn().1.themes.keys() }

pub fn highlight(ui: &Ui, t: &Theme, lang: &str, code: &str) -> LayoutJob {
    if t.syntax == 255 {
        return LayoutJob::simple(code.to_owned(), t.mono(), t.code_ink, f32::INFINITY);
    }
    let key = (t.code_size * 8.0) as u64 | (u64::from(t.syntax) << 16);
    ui.memory_mut(|m| m.caches.cache::<egui::cache::FrameCache<LayoutJob, Hl>>().get((lang, code, key)).clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_lists_and_code() {
        let b = parse("# T\n\n1. one\n   - sub\n2. two\n\n```rust\nfn x(){}\n```\n");
        assert!(matches!(&b[0], Block::Head(1, _)));
        let Block::Item { marker, blocks, .. } = &b[1] else { panic!() };
        assert_eq!(marker, "1.");
        assert!(blocks.iter().any(|b| matches!(b, Block::Item { depth: 1, .. })));
        assert!(matches!(&b[2], Block::Item { marker, .. } if marker == "2."));
        assert!(matches!(&b[3], Block::Code(l, c) if l == "rust" && c == "fn x(){}"));
    }
    #[test]
    fn unfinished_stream_does_not_panic() {
        for s in ["```", "**bo", "| a | b |\n|--", "- ", "[x](", "> "] {
            parse(s);
        }
    }
    #[test]
    fn table_rows() {
        let b = parse("| a | b |\n|---|---|\n| 1 | **2** |\n");
        let Block::Table(r) = &b[0] else { panic!() };
        assert_eq!((r.len(), r[0].len()), (2, 2));
        assert!(r[1][1][0].bold);
    }

    #[test]
    fn chat_reply_fits_when_resized_without_changing_code() {
        let ctx = Context::default();
        let t = Theme::new(&crate::settings::Settings::default());
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(bold(), fonts.families[&FontFamily::Proportional].clone());
        ctx.set_fonts(fonts);
        let token = "verylongunbrokentoken".repeat(12);
        let src = format!("> - [{token}](https://example.org)\n\n```rust\n{token}\n```\n\n\
                           | Function | Argument | Result |\n|---|---|---|\n| {token} | {token} | {token} |\n\n\
                           ```mermaid\nflowchart LR\nA --> B & C & D & E --> F --> G --> H\n```");
        let blocks = parse(&src);
        for width in [720.0, 220.0, 355.0] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    show(ui, &t, &blocks, t.text);
                    assert!(ui.min_rect().width() <= width + 1.0, "{width} expanded to {:?}", ui.min_rect());
                });
            });
            output.textures_delta.clear();
            let runs: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(text) => Some(&text.galley),
                _ => None,
            }).collect();
            assert!(runs.iter().all(|g| g.size().x <= width + 1.0));
            // Link, highlighted code and all three table values, including the stacked layout.
            assert_eq!(runs.iter().filter(|g| g.text().contains(&token)).count(), 5);
            assert!(runs.iter().any(|g| g.text() == token && g.rows.len() > 1));
        }
    }
}

/// An SVG block drawn as a picture, kept so it is drawn only once.
fn svg_picture(ui: &Ui, src: &str) -> Option<TextureHandle> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    let id = Id::unique(("svg-block", h.finish()));
    if let Some(v) = ui.ctx().data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return v;
    }
    let tex = crate::svg::render(src.as_bytes(), 1600.0).ok().map(|c| ui.ctx().load_texture(format!("svg {}", h.finish()), c, TextureOptions::LINEAR));
    ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

#[test]
fn streaming_changes_ink_only_until_the_last_batch_settles() {
    let mut reveal = Reveal::default();
    let job = |s: &str| LayoutJob::simple(s.into(), FontId::default(), Color32::WHITE, 200.);
    assert!(!reveal.apply(&mut job("hi"), 0., 0.15, false));
    assert!(reveal.apply(&mut job("hi ✨"), 0.1, 0.15, false));
    let mut j = job("hi ✨ there");
    assert!(reveal.apply(&mut j, 0.15, 0.15, false));
    assert_eq!(j.sections.len(), 3);
    assert_eq!(j.sections[0].format.color, Color32::WHITE);
    assert_eq!(&j.text[j.sections[1].byte_range.start.0..j.sections[1].byte_range.end.0], " ✨");
    assert!(j.sections[1].format.color.a() > j.sections[2].format.color.a());
    assert!(!reveal.apply(&mut job("hi ✨ there"), 0.31, 0.15, false));
    assert!(!reveal.apply(&mut job("new"), 0.32, 0.15, false));
}

#[test]
fn a_burst_of_text_appears_word_by_word_and_settles() {
    let mut reveal = Reveal::default();
    let line = "one two three four five six";
    let job = |s: &str| LayoutJob::simple(s.into(), FontId::default(), Color32::WHITE, 200.);
    assert!(reveal.apply(&mut job("one"), 0., 0.2, true));
    let mut j = job(line);
    assert!(reveal.apply(&mut j, 0.1, 0.2, true));
    assert_eq!(j.text, line);
    let mut j = job(line);
    assert!(reveal.apply(&mut j, 0.25, 0.2, true));
    let ink: Vec<u8> = j.sections.iter().map(|s| s.format.color.a()).collect();
    assert!(ink.len() > 4 && ink.windows(2).all(|w| w[0] >= w[1]) && ink[0] > ink[ink.len() - 1], "{ink:?}");
    let mut j = job(line);
    assert!(!reveal.apply(&mut j, 0.7, 0.2, true));
    assert_eq!(j.sections.len(), 1);
}
