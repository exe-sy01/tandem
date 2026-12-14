//! Markdown to native text. Parsed once per message revision and cached by the chat view.
use super::theme::{Theme, bold, mix};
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
            Event::Start(Tag::Link { dest_url, .. }) => st.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link) => st.link = None,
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
        let mut f = TextFormat { font_id: font, color: if s.link.is_some() { t.accent } else { col }, italics: s.italic, ..Default::default() };
        if d == 0.0 {
            f.line_height = Some((t.size * 1.5).round());
        }
        if s.code {
            f.background = t.raised;
            f.expand_bg = 2.0;
            f.color = mix(t.text, t.accent, 0.25);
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

pub fn show(ui: &mut Ui, t: &Theme, bl: &[Block], col: Color32) -> Option<Click> {
    let mut click = None;
    ui.spacing_mut().item_spacing.y = 8.0;
    for (n, b) in bl.iter().enumerate() {
        match b {
            Block::Para(s) => text(ui, s, job(s, t, 0.0, false, col), &mut click),
            Block::Head(l, s) => {
                if n > 0 {
                    ui.add_space(6.0);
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
                    ui.add_space(if *depth > 0 { 4.0 } else { 2.0 });
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, t.size * 1.5), Sense::hover());
                    ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, marker, t.f(-0.5), t.muted);
                    ui.vertical(|ui| {
                        if let Some(c) = show(ui, t, blocks, col) {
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
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            if let Some(c) = show(ui, t, q, t.muted) {
                                click = Some(c);
                            }
                        });
                    })
                    .response
                    .rect;
                ui.painter().vline(r.left() + 3.0, r.y_range(), Stroke::new(2.0, t.line));
            }
            Block::Table(rows) => table(ui, t, rows, n, col),
            Block::Rule => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, t.line));
            }
        }
    }
    click
}

fn table(ui: &mut Ui, t: &Theme, rows: &[Vec<Vec<Span>>], n: usize, col: Color32) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return;
    }
    ScrollArea::horizontal().id_salt(("tbl", n)).show(ui, |ui| {
        let max = ((ui.available_width() - 8.0) / cols as f32 - 22.0).max(90.0);
        // Natural width per column, capped so wide tables wrap.
        let mut w = vec![0.0f32; cols];
        let jobs: Vec<Vec<LayoutJob>> = rows.iter().enumerate().map(|(i, r)| r.iter().map(|c| job(c, t, -0.5, i == 0, col)).collect()).collect();
        for r in &jobs {
            for (k, j) in r.iter().enumerate() {
                let mut j = j.clone();
                j.wrap.max_width = f32::INFINITY;
                w[k] = w[k].max(ui.fonts_mut(|f| f.layout_job(j)).size().x.min(max * 1.6)).max(30.0);
            }
        }
        for (i, r) in jobs.into_iter().enumerate() {
            let g: Vec<_> = r
                .into_iter()
                .enumerate()
                .map(|(k, mut j)| {
                    j.wrap.max_width = w[k];
                    ui.fonts_mut(|f| f.layout_job(j))
                })
                .collect();
            let h = g.iter().map(|g| g.size().y).fold(0.0, f32::max) + 10.0;
            let total = w.iter().sum::<f32>() + cols as f32 * 20.0;
            let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
            let mut x = rect.left() + 6.0;
            for (k, g) in g.into_iter().enumerate() {
                ui.painter().galley(pos2(x, rect.top() + 5.0), g, col);
                x += w[k] + 20.0;
            }
            ui.painter().hline(rect.x_range(), rect.bottom() + 1.0, Stroke::new(1.0, if i == 0 { t.muted.gamma_multiply(0.6) } else { t.line }));
            ui.spacing_mut().item_spacing.y = 2.0;
        }
    });
    ui.add_space(6.0);
}

pub fn code(ui: &mut Ui, t: &Theme, lang: &str, c: &str) {
    Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r()).inner_margin(Margin { left: 12, right: 6, top: 4, bottom: 10 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(if lang.is_empty() { "text" } else { lang }).font(t.f(-2.5)).color(t.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, t, ic::COPY, "Copy code").clicked() {
                    ui.ctx().copy_text(c.to_string());
                }
            });
        });
        let id = ui.scope_id().with(("code", c.len(), lang));
        ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
            ui.add(Label::new(highlight(ui, t, lang, c)).extend().selectable(true));
        });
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
        let dark = key & 1 == 1;
        let size = (key >> 1) as f32 / 8.0;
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
        let th = &ts.themes[if dark { "base16-ocean.dark" } else { "InspiredGitHub" }];
        let mut h = HighlightLines::new(sx, th);
        let mut j = LayoutJob::default();
        let base = if dark { Color32::from_rgb(205, 211, 220) } else { Color32::from_rgb(40, 44, 52) };
        for line in code.split_inclusive('\n') {
            // Very long lines are usually minified data; colouring them is slow and useless.
            match (line.len() < 2000).then(|| h.highlight_line(line, ss)) {
                Some(Ok(parts)) => {
                    for (s, p) in parts {
                        let f = s.foreground;
                        j.append(p, 0.0, TextFormat::simple(font.clone(), Color32::from_rgb(f.r, f.g, f.b)));
                    }
                }
                _ => j.append(line, 0.0, TextFormat::simple(font.clone(), base)),
            }
        }
        j.wrap.max_width = f32::INFINITY;
        j
    }
}
pub fn highlight(ui: &Ui, t: &Theme, lang: &str, code: &str) -> LayoutJob {
    let key = ((t.code_size * 8.0) as u64) << 1 | t.dark as u64;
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
