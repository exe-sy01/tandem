//! Diagrams the agents draw: Mermaid flowcharts, or the same thing as JSON. Tandem lays them out
//! and paints them in its own colours, so they read as part of the conversation.
use crate::ui::theme::Theme;
use egui::*;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NodeShape {
    Box,
    Round,
    Diamond,
    Circle,
    Data,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub dashed: bool,
    pub arrow: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    /// Left to right, instead of top to bottom.
    pub across: bool,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

const MAX: usize = 80;

impl Diagram {
    fn node(&mut self, id: &str, label: Option<String>, shape: Option<NodeShape>, group: &Option<String>) -> Option<usize> {
        if let Some(n) = self.nodes.iter().position(|n| n.id == id) {
            let n = &mut self.nodes[n];
            if let Some(l) = label {
                n.label = l;
            }
            if let Some(s) = shape {
                n.shape = s;
            }
            return self.nodes.iter().position(|x| x.id == id);
        }
        if self.nodes.len() >= MAX {
            return None;
        }
        self.nodes.push(Node { id: id.into(), label: label.unwrap_or_else(|| id.into()), shape: shape.unwrap_or(NodeShape::Box), group: group.clone() });
        Some(self.nodes.len() - 1)
    }

    /// {"direction":"down"|"right","nodes":[{"id","label","shape","group"}],"edges":[{"from","to","label","dashed"}]}
    pub fn from_json(v: &Value) -> Option<Diagram> {
        let mut d = Diagram { across: matches!(v["direction"].as_str(), Some("right" | "LR" | "across")), ..Default::default() };
        for n in v["nodes"].as_array()? {
            let id = n["id"].as_str().or(n["label"].as_str())?;
            let shape = match n["shape"].as_str().unwrap_or("box") {
                "round" | "pill" => NodeShape::Round,
                "diamond" | "decision" => NodeShape::Diamond,
                "circle" => NodeShape::Circle,
                "data" | "database" | "store" => NodeShape::Data,
                _ => NodeShape::Box,
            };
            d.node(id, n["label"].as_str().map(clean), Some(shape), &n["group"].as_str().map(String::from));
        }
        for e in v["edges"].as_array().into_iter().flatten() {
            let (Some(a), Some(b)) = (e["from"].as_str(), e["to"].as_str()) else { continue };
            let (Some(from), Some(to)) = (d.node(a, None, None, &None), d.node(b, None, None, &None)) else { continue };
            d.edges.push(Edge { from, to, label: e["label"].as_str().map(clean).unwrap_or_default(), dashed: e["dashed"] == true, arrow: e["arrow"] != false });
        }
        (!d.nodes.is_empty()).then_some(d)
    }

    /// The flowchart part of Mermaid: nodes, shapes, links with labels, subgraphs.
    pub fn from_mermaid(src: &str) -> Option<Diagram> {
        let mut lines = src.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("%%"));
        let head = lines.next()?;
        let mut w = head.split_whitespace();
        if !matches!(w.next()?, "graph" | "flowchart") {
            return None;
        }
        let mut d = Diagram { across: matches!(w.next().map(|x| x.trim_end_matches(';')), Some("LR" | "RL")), ..Default::default() };
        let mut group: Option<String> = None;
        for line in lines {
            for st in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                let word = st.split_whitespace().next().unwrap_or("");
                match word {
                    "subgraph" => {
                        let rest = st["subgraph".len()..].trim();
                        let title = match (rest.find('['), rest.rfind(']')) {
                            (Some(a), Some(b)) if b > a => &rest[a + 1..b],
                            _ => rest,
                        };
                        group = Some(clean(title));
                        continue;
                    }
                    "end" => {
                        group = None;
                        continue;
                    }
                    "classDef" | "class" | "style" | "linkStyle" | "click" | "direction" => continue,
                    _ => {}
                }
                d.statement(st, &group);
            }
        }
        (!d.nodes.is_empty()).then_some(d)
    }

    fn statement(&mut self, st: &str, group: &Option<String>) {
        let mut p = Scan { s: st, i: 0 };
        let Some(mut left) = self.refs(&mut p, group) else { return };
        loop {
            p.space();
            let Some((label, dashed, arrow)) = p.link() else { return };
            p.space();
            let Some(right) = self.refs(&mut p, group) else { return };
            for a in &left {
                for b in &right {
                    self.edges.push(Edge { from: *a, to: *b, label: label.clone(), dashed, arrow });
                }
            }
            left = right;
        }
    }

    /// One node, or several joined with &.
    fn refs(&mut self, p: &mut Scan, group: &Option<String>) -> Option<Vec<usize>> {
        let mut out = vec![];
        loop {
            p.space();
            let (id, label, shape) = p.node()?;
            out.push(self.node(&id, label, shape, group)?);
            p.space();
            if !p.eat("&") {
                return Some(out);
            }
        }
    }
}

struct Scan<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Scan<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }
    fn space(&mut self) {
        let r = self.rest();
        self.i += r.len() - r.trim_start().len();
    }
    fn eat(&mut self, x: &str) -> bool {
        let ok = self.rest().starts_with(x);
        if ok {
            self.i += x.len();
        }
        ok
    }
    fn until(&mut self, end: &str) -> Option<String> {
        let n = self.rest().find(end)?;
        let v = self.rest()[..n].to_string();
        self.i += n + end.len();
        Some(v)
    }

    fn node(&mut self) -> Option<(String, Option<String>, Option<NodeShape>)> {
        let r = self.rest();
        let b = r.as_bytes();
        let mut n = 0;
        // Letters, digits and _; a - only when it is not the start of a link.
        while n < b.len() && (b[n].is_ascii_alphanumeric() || b[n] == b'_' || b[n] >= 0x80 || b[n] == b'-' && !matches!(b.get(n + 1), Some(b'-' | b'.' | b'>'))) {
            n += 1;
        }
        while !r.is_char_boundary(n) {
            n += 1;
        }
        if n == 0 {
            return None;
        }
        let id = r[..n].to_string();
        self.i += n;
        let forms: [(&str, &str, NodeShape); 10] = [
            ("([", "])", NodeShape::Round),
            ("[[", "]]", NodeShape::Box),
            ("[(", ")]", NodeShape::Data),
            ("((", "))", NodeShape::Circle),
            ("{{", "}}", NodeShape::Diamond),
            ("[/", "/]", NodeShape::Box),
            ("[", "]", NodeShape::Box),
            ("(", ")", NodeShape::Round),
            ("{", "}", NodeShape::Diamond),
            (">", "]", NodeShape::Box),
        ];
        for (open, close, shape) in forms {
            if self.eat(open) {
                let l = self.until(close)?;
                return Some((id, Some(clean(&l)), Some(shape)));
            }
        }
        Some((id, None, None))
    }

    /// --> --- -.-> ==> --x, with |a label| or -- a label -->.
    fn link(&mut self) -> Option<(String, bool, bool)> {
        let r = self.rest();
        let run = r.find(|c: char| !"-.=<>".contains(c)).unwrap_or(r.len());
        if run < 2 {
            return None;
        }
        let tok = &r[..run];
        let mut label = String::new();
        let (dashed, mut arrow) = (tok.contains('.'), tok.ends_with('>'));
        self.i += run;
        // -- words --> : the words are the label.
        if !arrow && matches!(tok, "--" | "-." | "==") && self.rest().starts_with(' ') {
            let ends = ["-->", ".->", "==>", "---", "-.-", "==="];
            let r = self.rest();
            let (at, end) = ends.iter().filter_map(|e| r.find(e).map(|n| (n, *e))).min()?;
            label = clean(&r[..at]);
            self.i += at + end.len();
            let r = self.rest();
            let more = r.find(|c: char| !"-.=>".contains(c)).unwrap_or(r.len());
            self.i += more;
            arrow = end.ends_with('>') || r[..more].ends_with('>');
        } else if (tok.ends_with('-') || tok.ends_with('=')) && (self.rest().starts_with('x') || self.rest().starts_with('o')) && self.rest()[1..].starts_with([' ', '|']) {
            self.i += 1;
            arrow = true;
        }
        self.space();
        if self.eat("|") {
            label = clean(&self.until("|")?);
        }
        Some((label, dashed, arrow))
    }
}

fn clean(s: &str) -> String {
    let s = s.trim().trim_matches('"').trim();
    s.replace("<br/>", "\n").replace("<br>", "\n").replace("<br />", "\n").replace("&quot;", "\"").replace("&amp;", "&")
}

/// Where everything goes, before it is painted.
struct Placed {
    rects: Vec<Rect>,
    size: Vec2,
    back: Vec<bool>,
    across: bool,
}

#[cfg(test)]
fn layers(d: &Diagram) -> Vec<usize> {
    layering(d).0
}

/// Each node's layer, and which edges point back up against the flow.
fn layering(d: &Diagram) -> (Vec<usize>, Vec<bool>) {
    let n = d.nodes.len();
    // Edges that close a loop are left out, so the rest can be put in order.
    let mut state = vec![0u8; n];
    let mut keep = vec![true; d.edges.len()];
    fn visit(v: usize, d: &Diagram, state: &mut [u8], keep: &mut [bool]) {
        state[v] = 1;
        for (k, e) in d.edges.iter().enumerate() {
            if e.from != v || e.from == e.to {
                continue;
            }
            match state[e.to] {
                0 => visit(e.to, d, state, keep),
                1 => keep[k] = false,
                _ => {}
            }
        }
        state[v] = 2;
    }
    for v in 0..n {
        if state[v] == 0 {
            visit(v, d, &mut state, &mut keep);
        }
    }
    let mut layer = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for (k, e) in d.edges.iter().enumerate() {
            if keep[k] && e.from != e.to && layer[e.to] < layer[e.from] + 1 {
                layer[e.to] = layer[e.from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let back = d.edges.iter().map(|e| e.from != e.to && layer[e.to] <= layer[e.from]).collect();
    (layer, back)
}

fn place(ui: &Ui, t: &Theme, d: &Diagram, font: &FontId, width: f32) -> (Placed, Vec<std::sync::Arc<Galley>>) {
    let (layer, back) = layering(d);
    let deep = layer.iter().copied().max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![vec![]; deep];
    for (v, l) in layer.iter().enumerate() {
        rows[*l].push(v);
    }
    // Each node near the middle of what it connects to, a few times over.
    let mut pos = vec![0f32; d.nodes.len()];
    for r in &rows {
        for (k, v) in r.iter().enumerate() {
            pos[*v] = k as f32;
        }
    }
    for pass in 0..6 {
        let order: Vec<usize> = if pass % 2 == 0 { (1..deep).collect() } else { (0..deep.saturating_sub(1)).rev().collect() };
        for l in order {
            let mut want: Vec<(f32, usize)> = rows[l]
                .iter()
                .map(|v| {
                    let near: Vec<f32> = d
                        .edges
                        .iter()
                        .filter_map(|e| if e.to == *v && layer[e.from] != l { Some(pos[e.from]) } else if e.from == *v && layer[e.to] != l { Some(pos[e.to]) } else { None })
                        .collect();
                    (if near.is_empty() { pos[*v] } else { near.iter().sum::<f32>() / near.len() as f32 }, *v)
                })
                .collect();
            want.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[l] = want.iter().map(|x| x.1).collect();
            for (k, v) in rows[l].iter().enumerate() {
                pos[*v] = k as f32;
            }
        }
    }
    let wrap = (width - 28.0).clamp(72.0, if d.across { 150.0 } else { 170.0 });
    let galleys: Vec<_> = d.nodes.iter().map(|n| ui.fonts_mut(|f| f.layout(n.label.clone(), font.clone(), t.text, wrap))).collect();
    let size = |v: usize| {
        let g = galleys[v].size();
        let mut s = vec2(g.x + 28.0, g.y + 18.0).max(vec2(72.0, 34.0));
        match d.nodes[v].shape {
            NodeShape::Diamond => s = vec2(s.x * 1.45, s.y * 1.6),
            NodeShape::Circle => s = Vec2::splat(s.x.max(s.y) * 1.05),
            _ => {}
        }
        s
    };
    // Prefer the requested direction. A long chain can turn down in a narrow
    // chat, while many parallel nodes often fit better from left to right.
    let lanes = back.iter().filter(|b| **b).count() as f32;
    let extra = if lanes > 0.0 { 22.0 + 12.0 * lanes } else { 0.0 };
    let across_w = rows.iter().map(|r| r.iter().map(|v| size(*v).x).fold(0.0, f32::max)).sum::<f32>()
        + 70.0 * (deep - 1) as f32;
    let down_w = rows.iter().map(|r| r.iter().map(|v| size(*v).x).sum::<f32>() + 26.0 * r.len().saturating_sub(1) as f32)
        .fold(0.0, f32::max) + extra;
    let requested_w = if d.across { across_w } else { down_w };
    let across = if requested_w <= width { d.across } else { across_w < down_w };
    let (gap_row, gap_col) = if across { (70.0, 22.0) } else { (52.0, 26.0) };
    let mut rects = vec![Rect::NOTHING; d.nodes.len()];
    // How much room each layer needs along and across.
    let span: Vec<f32> = rows.iter().map(|r| r.iter().map(|v| if across { size(*v).y } else { size(*v).x }).sum::<f32>() + gap_col * r.len().saturating_sub(1) as f32).collect();
    let widest = span.iter().copied().fold(0.0, f32::max);
    let mut along = 0.0;
    for (r, total) in rows.iter().zip(span) {
        let thick = r.iter().map(|v| if across { size(*v).x } else { size(*v).y }).fold(0.0, f32::max);
        let mut at = (widest - total) / 2.0;
        for v in r {
            let s = size(*v);
            let rect = if across {
                Rect::from_min_size(pos2(along + (thick - s.x) / 2.0, at), s)
            } else {
                Rect::from_min_size(pos2(at, along + (thick - s.y) / 2.0), s)
            };
            rects[*v] = rect;
            at += if across { s.y } else { s.x } + gap_col;
        }
        along += thick + gap_row;
    }
    let along = (along - gap_row).max(0.0);
    // Room beside the flow for the lines that go back.
    let size = if across { vec2(along, widest + extra) } else { vec2(widest + extra, along) };
    (Placed { rects, size, back, across }, galleys)
}

fn tone(t: &Theme, group: Option<&str>, d: &Diagram) -> Color32 {
    let Some(g) = group else { return t.accent };
    let mut names: Vec<&str> = d.nodes.iter().filter_map(|n| n.group.as_deref()).collect();
    names.dedup();
    let k = names.iter().position(|x| *x == g).unwrap_or(0);
    let hues = [t.accent, t.good, t.warn, Color32::from_rgb(0xB0, 0x7C, 0xE8), Color32::from_rgb(0x4F, 0xB3, 0xBF), Color32::from_rgb(0xE0, 0x7A, 0x5F)];
    hues[k % hues.len()]
}

fn bezier(a: Pos2, b: Pos2, across: bool) -> Vec<Pos2> {
    let (c1, c2) = if across {
        let m = (b.x - a.x) * 0.5;
        (a + vec2(m, 0.0), b - vec2(m, 0.0))
    } else {
        let m = (b.y - a.y) * 0.5;
        (a + vec2(0.0, m), b - vec2(0.0, m))
    };
    curve(a, c1, c2, b)
}

fn curve(a: Pos2, c1: Pos2, c2: Pos2, b: Pos2) -> Vec<Pos2> {
    (0..=20)
        .map(|k| {
            let s = k as f32 / 20.0;
            let u = 1.0 - s;
            (a.to_vec2() * u * u * u + c1.to_vec2() * 3.0 * u * u * s + c2.to_vec2() * 3.0 * u * s * s + b.to_vec2() * s * s * s).to_pos2()
        })
        .collect()
}

/// Where a line from the middle of r towards p leaves its edge.
fn exit(r: Rect, toward: Pos2, across: bool, out: bool) -> Pos2 {
    if across {
        if out == (toward.x >= r.center().x) { pos2(if out { r.right() } else { r.left() }, r.center().y) } else { pos2(r.center().x, if toward.y > r.center().y { r.bottom() } else { r.top() }) }
    } else if out == (toward.y >= r.center().y) {
        pos2(r.center().x, if out { r.bottom() } else { r.top() })
    } else {
        pos2(if toward.x > r.center().x { r.right() } else { r.left() }, r.center().y)
    }
}

pub fn show(ui: &mut Ui, t: &Theme, d: &Diagram) {
    let font = t.f(-1.0);
    let pad = if d.nodes.iter().any(|n| n.group.is_some()) { 28.0 } else { 14.0 };
    let avail = ui.available_width().max(1.0);
    let (p, galleys) = place(ui, t, d, &font, avail - 2.0 * pad);
    let need = p.size + Vec2::splat(pad * 2.0);
    let scale = (avail / need.x).min(1.0);
    let (view, _) = ui.allocate_exact_size(vec2(avail, need.y * scale), Sense::hover());
    let rect = Rect::from_min_size(view.min, view.size() / scale);
    let transform = emath::TSTransform::new(view.min.to_vec2() * (1.0 - scale), scale);
    let draw = |ui: &mut Ui| {
        let off = rect.min.to_vec2() + vec2(pad + ((rect.width() - need.x) / 2.0).max(0.0), pad);
        let r = |v: usize| p.rects[v].translate(off);
        let mut painter = ui.painter().clone();
        // The visual transform scales clip rectangles along with the shapes.
        painter.set_clip_rect(transform.inverse() * view.intersect(ui.clip_rect()));
        // Groups behind everything.
        let mut groups: Vec<&str> = d.nodes.iter().filter_map(|n| n.group.as_deref()).collect();
        groups.sort();
        groups.dedup();
        for g in groups {
            let b = d.nodes.iter().enumerate().filter(|(_, n)| n.group.as_deref() == Some(g)).map(|(v, _)| r(v)).fold(Rect::NOTHING, |a, b| a.union(b)).expand2(vec2(10.0, 22.0)).translate(vec2(0.0, -6.0));
            let col = tone(t, Some(g), d);
            painter.rect(b, CornerRadius::same(10), t.tint(col, 0.04), Stroke::new(1.0, t.tint(col, 0.3)), StrokeKind::Inside);
            painter.text(b.left_top() + vec2(10.0, 5.0), Align2::LEFT_TOP, g, t.f(-3.0), t.muted);
        }
        let line = t.muted.gamma_multiply(0.85);
        let edge = p.rects.iter().fold(Rect::NOTHING, |a, b| a.union(*b)).translate(off);
        let mut lane = 0.0;
        for (k, e) in d.edges.iter().enumerate() {
            let (ra, rb) = (r(e.from), r(e.to));
            if e.from == e.to {
                let c = ra.right_center();
                painter.add(Shape::line(vec![c + vec2(0.0, -6.0), c + vec2(18.0, -14.0), c + vec2(18.0, 14.0), c + vec2(0.0, 6.0)], Stroke::new(1.4, line)));
                continue;
            }
            let pts = if p.back[k] {
                // Back round the outside, beside everything else.
                lane += 12.0;
                if p.across {
                    let (a, b) = (ra.center_bottom(), rb.center_bottom());
                    let y = edge.bottom() + 10.0 + lane;
                    curve(a, pos2(a.x, y), pos2(b.x, y), b)
                } else {
                    let (a, b) = (ra.right_center(), rb.right_center());
                    let x = edge.right() + 10.0 + lane;
                    curve(a, pos2(x, a.y), pos2(x, b.y), b)
                }
            } else {
                bezier(exit(ra, rb.center(), p.across, true), exit(rb, ra.center(), p.across, false), p.across)
            };
            if e.dashed {
                painter.extend(Shape::dashed_line(&pts, Stroke::new(1.4, line), 5.0, 4.0));
            } else {
                painter.add(Shape::line(pts.clone(), Stroke::new(1.4, line)));
            }
            if e.arrow {
                let tip = pts[pts.len() - 1];
                let dir = (tip - pts[pts.len() - 3]).normalized();
                let side = vec2(-dir.y, dir.x) * 4.5;
                painter.add(Shape::convex_polygon(vec![tip, tip - dir * 9.0 + side, tip - dir * 9.0 - side], line, Stroke::NONE));
            }
            if !e.label.is_empty() {
                let mid = pts[10];
                let g = ui.fonts_mut(|f| f.layout(e.label.clone(), t.f(-3.0), t.muted, 140.0));
                let b = Rect::from_center_size(mid, g.size() + vec2(10.0, 4.0));
                painter.rect_filled(b, CornerRadius::same(4), t.bg);
                painter.galley(b.min + vec2(5.0, 2.0), g, t.muted);
            }
        }
        for (v, n) in d.nodes.iter().enumerate() {
            let b = r(v);
            let col = tone(t, n.group.as_deref(), d);
            let (fill, stroke) = (mix_fill(t, col), Stroke::new(1.3, t.tint(col, 0.75)));
            match n.shape {
                NodeShape::Box => {
                    painter.rect(b, CornerRadius::same(7), fill, stroke, StrokeKind::Inside);
                }
                NodeShape::Round => {
                    painter.rect(b, CornerRadius::same((b.height() / 2.0) as u8), fill, stroke, StrokeKind::Inside);
                }
                NodeShape::Circle => {
                    painter.circle(b.center(), b.width() / 2.0, fill, stroke);
                }
                NodeShape::Diamond => {
                    let c = b.center();
                    painter.add(Shape::convex_polygon(vec![pos2(c.x, b.top()), pos2(b.right(), c.y), pos2(c.x, b.bottom()), pos2(b.left(), c.y)], fill, stroke));
                }
                NodeShape::Data => {
                    painter.rect(b, CornerRadius::same(4), fill, stroke, StrokeKind::Inside);
                    painter.line_segment([b.left_top() + vec2(0.0, 7.0), b.right_top() + vec2(0.0, 7.0)], stroke);
                }
            }
            let g = galleys[v].clone();
            painter.galley(b.center() - g.size() / 2.0, g, t.text);
        }
    };
    if scale < 1.0 {
        ui.new_child(UiBuilder::new().max_rect(view)).with_visual_transform(transform, draw);
    } else {
        draw(ui);
    }
    if scale < 0.8 {
        CollapsingHeader::new("Read diagram as text").id_salt(ui.next_auto_id()).show(ui, |ui| {
            for (i, node) in d.nodes.iter().enumerate() {
                ui.add(Label::new(RichText::new(&node.label).font(t.b(-1.0))).wrap());
                for edge in d.edges.iter().filter(|e| e.from == i) {
                    let arrow = if edge.arrow { "→" } else { "—" };
                    ui.add(Label::new(format!("{} {arrow} {}", edge.label, d.nodes[edge.to].label)).wrap());
                }
            }
        });
    }
}

fn mix_fill(t: &Theme, col: Color32) -> Color32 {
    crate::ui::theme::mix(t.raised, col, 0.10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagrams_reflow_before_reducing_text_size() {
        let chain = Diagram::from_mermaid("flowchart LR\nA --> B --> C --> D").unwrap();
        let branches = Diagram::from_mermaid("flowchart TD\nA --> B & C & D & E").unwrap();
        let t = Theme::new(&crate::settings::Settings::default());
        let mut output = Context::default().run_ui(Default::default(), |ui| {
            for d in [&chain, &branches] {
                let (wide, _) = place(ui, &t, d, &t.f(-1.0), 600.0);
                assert_eq!(wide.across, d.across);
                let (narrow, _) = place(ui, &t, d, &t.f(-1.0), 240.0);
                assert_ne!(narrow.across, d.across);
                assert!(narrow.size.x <= 240.0);
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn reads_mermaid_flowcharts() {
        let d = Diagram::from_mermaid(
            "flowchart LR\n  A[User asks] -->|message| B{Chat mode?}\n  B -- yes --> C(Each replies in turn)\n  B -.->|no| D[(Store)]\n  C --> E & F\n  subgraph Team [The team]\n  E[Claude]\n  end\n  %% comment\n  style A fill:#fff",
        )
        .unwrap();
        assert!(d.across);
        let names: Vec<&str> = d.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "D", "E", "F"]);
        assert_eq!(d.nodes[1].shape, NodeShape::Diamond);
        assert_eq!(d.nodes[2].label, "Each replies in turn");
        assert_eq!(d.nodes[3].shape, NodeShape::Data);
        let l: Vec<(&str, bool)> = d.edges.iter().map(|e| (e.label.as_str(), e.dashed)).collect();
        assert_eq!(l, [("message", false), ("yes", false), ("no", true), ("", false), ("", false)]);
        assert_eq!(d.nodes[4].label, "Claude");
        assert!(Diagram::from_mermaid("sequenceDiagram\nA->>B: hi").is_none());
        let d = Diagram::from_mermaid("graph TD\nstart-->finish").unwrap();
        assert_eq!((d.nodes.len(), d.edges.len(), d.across), (2, 1, false));
    }

    #[test]
    fn reads_json_and_survives_loops() {
        let d = Diagram::from_json(&serde_json::json!({"direction":"right","nodes":[{"id":"a","label":"Plan"},{"id":"b","shape":"diamond"}],"edges":[{"from":"a","to":"b"},{"from":"b","to":"a","dashed":true},{"from":"b","to":"c"}]})).unwrap();
        assert_eq!((d.nodes.len(), d.edges.len()), (3, 3));
        let l = layers(&d);
        assert!(l[1] > l[0] && l[2] > l[1]);
    }
}
