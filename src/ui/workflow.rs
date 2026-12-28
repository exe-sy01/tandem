use super::*;

#[derive(Default)]
pub(super) struct RecentOrder {
    keys: Vec<(i64, bool)>,
    rows: Vec<usize>,
}

impl RecentOrder {
    fn rows(&mut self, e: &Engine) -> &[usize] {
        let keys = e.sessions.iter().map(|s| (s.updated, s.archived));
        if self.keys.iter().copied().ne(keys.clone()) {
            self.keys.clear();
            self.keys.extend(keys);
            self.rows.clear();
            self.rows.extend((0..self.keys.len()).filter(|&i| !self.keys[i].1));
            self.rows.sort_by_key(|&i| std::cmp::Reverse(self.keys[i].0));
        }
        &self.rows
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Destination {
    Chat,
    Changes,
    Project,
}

impl Destination {
    fn open(self, e: &mut Engine) {
        e.set.dock_open = self != Self::Chat;
        e.set.plan_open = false;
        match self {
            Self::Changes => e.set.dock = "changes".into(),
            Self::Project => e.set.dock = "project".into(),
            Self::Chat => {}
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) struct Request {
    session: Option<String>,
    view: Option<Destination>,
}

impl Request {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn parse(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        if text == "workflow" {
            return Some(Self { session: None, view: None });
        }
        let (view, id) = text.split_once(' ')?;
        let view = match view {
            "chat" => Destination::Chat,
            "changes" => Destination::Changes,
            "project" => Destination::Project,
            _ => return None,
        };
        let session = uuid::Uuid::parse_str(id).ok()?.to_string();
        Some(Self { session: Some(session), view: Some(view) })
    }
}

impl App {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn open_workflow(&mut self, e: &mut Engine, request: Request) {
        self.workflow = true;
        e.set.side_open = true;
        self.page = Page::Chat;
        if let Some(id) = request.session {
            if !e.idx(&id).is_some_and(|i| !e.sessions[i].archived) {
                e.toast("This session is no longer available.", true);
                return;
            }
            if let Some(view) = request.view {
                view.open(e);
            }
            self.select(e, &id);
        }
    }

    pub(super) fn workflow_sidebar(&mut self, ui: &mut Ui, e: &mut Engine) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.label(strong("Workflow", &t, 3.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, &t, ic::X, "Return to chat list").clicked() {
                    self.workflow = false;
                }
            });
        });
        let mut pick = None;
        ui.add_space(4.);
        let order = self.workflow_order.rows(e);
        ScrollArea::vertical().id_salt("workflow-sessions").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(i) = self.cur.as_ref().and_then(|id| e.idx(id)) {
                let s = &e.sessions[i];
                let (status, color) = if !s.approvals.is_empty() {
                    ("Awaiting approval", t.warn)
                } else if s.any_busy() {
                    ("Working", t.accent)
                } else {
                    ("Ready", t.good)
                };
                Frame::new().fill(t.raised).inner_margin(12).corner_radius(t.r()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(Label::new(strong(&s.title, &t, 0.)).truncate()).on_hover_text(&s.title);
                    ui.add(Label::new(txt(util::place(&s.cwd), &t, -1., t.muted)).truncate()).on_hover_text(&s.cwd);
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.), Sense::hover());
                        dot(ui, &t, r.center(), color, s.any_busy());
                        ui.label(txt(status, &t, -1., color));
                        if !s.work.queue.is_empty() {
                            ui.label(txt(format!("·  {} queued", s.work.queue.len()), &t, -1., t.muted));
                        }
                    });
                });
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    if primary(ui, &t, "Resume chat").clicked() {
                        self.workflow = false;
                        self.page = Page::Chat;
                        Destination::Chat.open(e);
                    }
                    for (g, label, view) in
                        [(ic::GIT_BRANCH, "Changes", Destination::Changes), (ic::BOOK_OPEN, "Project", Destination::Project)]
                    {
                        let active = e.set.dock_open && e.set.dock.eq_ignore_ascii_case(label);
                        if icon_on(ui, &t, g, label, active).clicked() {
                            self.page = Page::Chat;
                            view.open(e);
                        }
                    }
                });
            }
            section(ui, &t, "Recent sessions");
            for &i in order {
                let s = &e.sessions[i];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::click());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let on = self.cur.as_ref() == Some(&s.id);
                let k = anim(ui, &t, resp.id, resp.hovered() || resp.has_focus());
                let fill = if on { t.tint(t.accent, 0.13) } else { theme::mix(t.panel, t.raised, k) };
                ui.painter().rect_filled(r, t.r_small(), fill);
                navigation::clipped(
                    ui,
                    &s.title,
                    r.left_center() + vec2(10., -10.),
                    r.width() - 20.,
                    t.b(-0.5),
                    if on { t.accent } else { t.text },
                );
                navigation::clipped(
                    ui,
                    &format!("{}  ·  {}", util::place(&s.cwd), util::ago(s.updated)),
                    r.left_center() + vec2(10., 10.),
                    r.width() - 20.,
                    t.f(-2.),
                    t.muted,
                );
                focus_ring(ui, &t, &resp);
                resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &s.title));
                if resp.on_hover_text(&s.cwd).clicked() {
                    pick = Some(s.id.clone());
                }
            }
        });
        if let Some(id) = pick {
            self.select(e, &id);
        }
    }
}

// DeskShell sends a short navigation request to this particular native window. Copy it
// before returning to Windows, then apply it on the next frame, outside the callback.
#[cfg(windows)]
pub(super) mod native {
    use super::Request;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::cell::RefCell;
    use windows_sys::Win32::{
        Foundation::HWND,
        System::DataExchange::COPYDATASTRUCT,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{WM_COPYDATA, WM_NCDESTROY},
        },
    };

    const TAG: usize = 0x44535731;
    thread_local! {
        static HOOK: RefCell<Option<(egui::Context, Option<Request>)>> = const { RefCell::new(None) };
    }

    pub fn take(frame: &eframe::Frame, ctx: &egui::Context) -> Option<Request> {
        HOOK.with_borrow_mut(|state| {
            if state.is_none() {
                let RawWindowHandle::Win32(w) = frame.window_handle().ok()?.as_raw() else {
                    return None;
                };
                if unsafe { SetWindowSubclass(w.hwnd.get() as HWND, Some(receive), TAG, 0) } == 0 {
                    return None;
                }
                *state = Some((ctx.clone(), None));
            }
            state.as_mut()?.1.take()
        })
    }

    unsafe extern "system" fn receive(hwnd: HWND, msg: u32, w: usize, l: isize, id: usize, _: usize) -> isize {
        if msg == WM_COPYDATA && l != 0 {
            // WM_COPYDATA supplies a mapped COPYDATASTRUCT valid for the duration of this call.
            let data = unsafe { &*(l as *const COPYDATASTRUCT) };
            if data.dwData == TAG {
                if data.lpData.is_null() || !(1..=64).contains(&data.cbData) {
                    return 0;
                }
                let bytes = unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
                if let Some(request) = Request::parse(bytes) {
                    let wake = HOOK.with_borrow_mut(|state| {
                        let (ctx, pending) = state.as_mut()?;
                        *pending = Some(request);
                        Some(ctx.clone())
                    });
                    if let Some(ctx) = wake {
                        ctx.request_repaint();
                        return 1;
                    }
                }
                return 0;
            }
        }
        if msg == WM_NCDESTROY {
            unsafe {
                RemoveWindowSubclass(hwnd, Some(receive), id);
            }
            HOOK.with_borrow_mut(|state| *state = None);
        }
        unsafe { DefSubclassProc(hwnd, msg, w, l) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_workflow_or_a_known_view_with_a_session_id() {
        assert!(Request::parse(b"workflow").unwrap().session.is_none());
        assert_eq!(Request::parse(b"project f0000000-0000-4000-8000-000000000001").unwrap().view, Some(Destination::Project));
        for invalid in [b"chat".as_slice(), b"project ..", b"run f0000000-0000-4000-8000-000000000001", &[255]] {
            assert!(Request::parse(invalid).is_none());
        }
    }
}
