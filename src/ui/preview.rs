//! A read-only sample workspace. Switching views never runs a terminal or changes a chat.
use super::*;

pub const VIEWS: [&str; 5] = ["Chat", "Studio", "Terminal", "Usage", "Settings"];
pub fn sample(ui: &mut Ui, t: &Theme, view: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(strong("Preview", t, 0.));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ComboBox::from_id_salt("sample-view")
                .width(120.)
                .selected_text(VIEWS[*view])
                .show_choices(ui, |ui| {
                    for (i, name) in VIEWS.iter().enumerate() {
                        ui.selectable_value(view, i, *name);
                    }
                });
        });
    });
    let k = (ui.available_width() / 580.)
        .min((ui.available_height() - 6.) / 364.)
        .clamp(0.25, 1.7);
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 364. * k), Sense::hover());
    let origin = pos2(space.center().x - 290. * k, space.top());
    let at = |x: f32, y: f32| origin + vec2(x * k, y * k);
    let rect = |x, y, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w * k, h * k));
    let p = ui.painter_at(space);
    let fill = |x, y, w, h, r: f32, c| {
        p.rect_filled(rect(x, y, w, h), r * k, c);
    };
    let radius = t.radius * 0.67;
    let text = |x, y, s: &str, size: f32, col, bold: bool| {
        let size = size * k * (t.size / 14.).clamp(0.88, 1.1);
        let font = if bold {
            FontId::new(size, theme::bold())
        } else {
            FontId::proportional(size)
        };
        p.text(at(x, y), Align2::LEFT_CENTER, s, font, col);
    };
    fill(0., 0., 580., 364., radius, t.panel);
    fill(142., 1., 437., 362., radius, t.bg);
    schemes::backdrop(ui, t, rect(142., 1., 437., 362.));
    p.rect_stroke(
        rect(0., 0., 580., 364.),
        radius * k,
        Stroke::new(t.border * k, t.line),
        StrokeKind::Inside,
    );
    brand(ui, rect(11., 9., 21., 21.), t.accent);
    text(38., 19., "Tandem", 15., t.text, true);
    let action_ink = if t.outlined { t.actions } else { t.on(t.actions) };
    if t.outlined {
        p.rect(rect(9., 43., 124., 26.), 6.*k, t.button, Stroke::new(1., t.line), StrokeKind::Inside);
    } else {
        fill(9., 43., 124., 26., radius, t.actions);
    }
    text(18., 56., "+   New chat", 12., action_ink, true);
    fill(9., 76., 124., 23., radius, t.field);
    text(18., 87., "Search chats", 11., t.muted, false);
    text(12., 122., "WORKSPACE", 9., t.muted, true);
    let rh = t.row_height * 0.72;
    fill(8., 135., 126., rh, radius, t.active_nav);
    text(16., 135. + rh / 2., "Launch review", 11., t.text, true);
    text(
        16.,
        151. + rh + t.nav_gap,
        "Design system",
        11.,
        t.muted,
        false,
    );
    text(
        16.,
        177. + rh + t.nav_gap,
        "Build notes",
        11.,
        t.muted,
        false,
    );
    for (i, label) in ["Workflow", "Usage", "Settings"].iter().enumerate() {
        text(16., 297. + i as f32 * 24., label, 11., t.muted, false);
    }
    fill(142., 1., 437., 39., radius, t.header);
    text(
        156.,
        20.,
        if *view == 0 {
            "Launch review"
        } else {
            VIEWS[*view]
        },
        14.,
        t.text,
        true,
    );
    fill(429., 9., 137., 22., radius, t.rail);
    text(440., 20., "Studio   /   Sessions", 11., t.accent, true);
    let agent = |x:f32, y:f32, a: Agent| {
        marks::paint(ui, a, at(x + 8., y), 16. * k, t.agent(a));
        text(x + 23., y, a.name(), 12., t.agent(a), true);
    };
    match *view {
        0 => {
            let w = 294. * t.bubble_width;
            fill(553. - w, 58., w, 42., radius, t.bubble);
            text(
                562. - w,
                79.,
                "Check the new layout.",
                12.,
                t.user_text,
                false,
            );
            agent(164., 121., Agent::Claude);
            text(
                188.,
                145.,
                "The workspace is ready to preview.",
                12.,
                t.agent_text,
                false,
            );
            fill(188., 163., 361., 25., radius, t.thinking);
            text(
                198.,
                176.,
                "Thinking    ·    Show details",
                11.,
                t.thinking_ink,
                false,
            );
            fill(188., 194., 361., 25., radius, t.command);
            text(
                198.,
                207.,
                "›_   Command    cargo test",
                11.,
                t.command_ink,
                false,
            );
            fill(188., 225., 361., 25., radius, t.peer);
            text(198., 238., "Claude   →   ChatGPT", 11., t.peer_ink, false);
            agent(164., 271., Agent::Codex);
            fill(160., 295., 400., 54., radius, t.composer);
            text(172., 310., "Message the team…", 11., t.muted, false);
            text(
                172.,
                334.,
                "+     Code      Claude and ChatGPT",
                11.,
                t.text,
                false,
            );
            if t.outlined {
                p.rect(rect(526.,319.,22.,22.), 6.*k, t.button, Stroke::new(1., t.line), StrokeKind::Inside);
            } else {
                p.circle_filled(at(537., 330.), 11. * k, t.actions);
            }
            text(533., 330., "↑", 14., action_ink, true);
        }
        1 => {
            text(
                160.,
                63.,
                "Live      Sessions      Workflow      Design      Plan",
                11.,
                t.muted,
                true,
            );
            text(160., 101., "Team activity", 18., t.text, true);
            for (i, a) in [Agent::Claude, Agent::Codex, Agent::Cursor]
                .into_iter()
                .enumerate()
            {
                let y = 130. + i as f32 * 64.;
                fill(
                    160.,
                    y,
                    209.,
                    54.,
                    radius,
                    if i == 0 { t.active_nav } else { t.raised },
                );
                agent(173., y + 17., a);
                text(
                    196.,
                    y + 37.,
                    ["Working", "Waiting for input", "Idle"][i],
                    11.,
                    t.muted,
                    false,
                );
            }
            fill(383., 130., 177., 182., radius, t.inspector);
            text(396., 152., "Current task", 13., t.text, true);
            text(396., 179., "Review changes", 11., t.muted, false);
            fill(396., 205., 147., 5., 2., t.line);
            fill(396., 205., 92., 5., 2., t.accent);
            text(396., 245., "3 steps complete", 11., t.good, false);
            text(396., 267., "1 pending review", 11., t.warn, false);
        }
        2 => {
            fill(159., 59., 401., 278., radius, t.terminal);
            for (i, (line, col)) in [
                ("$ cargo test", t.terminal_text),
                ("  Compiling workspace…", t.muted),
                ("  Finished test profile", t.good),
                ("  Running 24 checks", t.terminal_text),
                ("  All checks passed", t.good),
                ("$ ▏", t.caret),
            ]
            .into_iter()
            .enumerate()
            {
                p.text(
                    at(175., 84. + i as f32 * 26.),
                    Align2::LEFT_CENTER,
                    line,
                    FontId::monospace(t.code_size * k),
                    col,
                );
            }
        }
        3 => {
            text(160., 80., "Usage this week", 18., t.text, true);
            fill(160., 111., 400., 183., radius, t.raised);
            for (i, h) in [42., 88., 63., 120., 76., 101., 57.]
                .into_iter()
                .enumerate()
            {
                let x = 180. + i as f32 * 53.;
                fill(x, 270. - h, 34., h, 4., t.agent(Agent::Claude));
                fill(x, 270. - h * 0.35, 34., h * 0.35, 3., t.agent(Agent::Codex));
            }
            agent(170., 319., Agent::Claude);
            agent(301., 319., Agent::Codex);
        }
        _ => {
            text(163., 79., "Notifications", 18., t.text, true);
            fill(163., 107., 395., 210., radius, t.raised);
            for (i, name) in ["Approvals", "Plan ready", "Reply complete"]
                .into_iter()
                .enumerate()
            {
                let y = 136. + i as f32 * 43.;
                text(180., y, name, 12., t.text, false);
                let face = if i < 2 { t.accent } else { t.line };
                fill(504., y - 8., 32., 16., 8., face);
                p.circle_filled(at(if i < 2 { 528. } else { 512. }, y), 6. * k, t.on(face));
            }
            text(
                180.,
                281.,
                "API error  ·  Check your API key",
                12.,
                t.critical(t.raised),
                true,
            );
        }
    }
}
