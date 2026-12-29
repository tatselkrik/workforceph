//! Personal presentation preferences only. Always use the live, authorized card renderers.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Section {
    Totals,
    Reviews,
    Work,
    Attendance,
    Leave,
    Actions,
}

use Section::{Actions, Attendance, Leave, Reviews, Totals, Work};
impl Section {
    const ALL: [Self; 6] = [Totals, Reviews, Work, Attendance, Leave, Actions];

    fn name(self) -> &'static str {
        match self {
            Totals => "Daily totals",
            Reviews => "Needs your review",
            Work => "My work today",
            Attendance => "Today's attendance",
            Leave => "Pending leave",
            Actions => "Quick actions",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Totals => "Employee, attendance and leave counts",
            Reviews => "Decisions waiting for you",
            Work => "Your assignments and follow-ups",
            Attendance => "Today's check-ins and check-outs",
            Leave => "Recent pending requests",
            Actions => "Shortcuts for adding records",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    section: Section,
    show: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LayoutOrder([Item; Section::ALL.len()]);
impl Default for LayoutOrder {
    fn default() -> Self {
        Self(Section::ALL.map(|section| Item {
            section,
            show: true,
        }))
    }
}

impl LayoutOrder {
    fn visible(&self) -> impl Iterator<Item = Section> + '_ {
        self.0.iter().filter(|i| i.show).map(|i| i.section)
    }
    fn valid(&self) -> bool {
        self.visible().next().is_some()
            && Section::ALL
                .iter()
                .all(|s| self.0.iter().any(|i| i.section == *s))
    }
    fn shift(&mut self, i: usize, offset: isize) {
        if let Some(j) = i.checked_add_signed(offset)
            && i < self.0.len()
            && j < self.0.len()
        {
            self.0.swap(i, j);
        }
    }
    fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        match fs::File::open(path) {
            Ok(file) => {
                file.take(2049).read_to_end(&mut bytes)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        }
        if bytes.len() <= 2048
            && let Ok(layout) = serde_json::from_slice::<Self>(&bytes)
            && layout.valid()
        {
            return Ok(layout);
        }
        Err(io::ErrorKind::InvalidData.into())
    }
}

#[derive(Default)]
pub(super) struct State {
    user: Option<[u8; 32]>,
    file: Option<PathBuf>,
    current: LayoutOrder,
    draft: Option<LayoutOrder>,
    notice: Option<&'static str>,
    save_failed: bool,
}

pub(super) fn owner(data: &Snapshot) -> Option<[u8; 32]> {
    if !search_index::available(data)
        || data.company.id.is_nil()
        || (data.mode == Mode::Supabase && data.access.user_id.is_nil())
    {
        return None;
    }
    Some(
        Sha256::new()
            .chain_update(b"hr-overview-v1")
            .chain_update([u8::from(data.mode == Mode::Demo)])
            .chain_update(data.company.id.as_bytes())
            .chain_update(data.access.user_id.as_bytes())
            .finalize()
            .into(),
    )
}

impl State {
    pub(super) fn editing(&self) -> bool { self.draft.is_some() }

    pub(super) fn sync(&mut self, data: &Snapshot) {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        self.sync_at(data, base.as_deref());
    }
    fn sync_at(&mut self, data: &Snapshot, base: Option<&Path>) {
        let user = owner(data);
        if self.user == user && user.is_some() {
            return;
        }
        *self = Self {
            user,
            ..Default::default()
        };
        let Some(user) = user else { return };
        if data.mode == Mode::Demo {
            return;
        }
        let Some(root) = base.filter(|p| p.is_absolute()) else {
            self.notice = Some("Local storage unavailable. Changes last until sign-out.");
            return;
        };
        let path = root
            .join("HRIS Desktop")
            .join("overview")
            .join(format!("{:x}.json", Sha256::digest(user)));
        match LayoutOrder::load(&path) {
            Ok(layout) => {
                self.current = layout;
                self.file = Some(path);
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                self.notice = Some(
                    "The saved layout is invalid. Showing defaults until you save a new layout.",
                );
                self.file = Some(path);
            }
            Err(_) => {
                self.notice = Some("Could not read your layout. Changes last until sign-out.")
            }
        }
    }

    fn save(&mut self) {
        let Some(layout) = self.draft.filter(|l| self.user.is_some() && l.valid()) else {
            return;
        };
        if let Some(path) = &self.file {
            let result =
                save_local_preference(path, |f| f.write_all(&serde_json::to_vec(&layout)?));
            self.save_failed = result.is_err();
            if self.save_failed {
                return;
            }
            self.notice = None;
        }
        self.current = layout;
        self.draft = None;
    }

    pub(super) fn header(&mut self, ui: &mut Ui, title: &str) {
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new(title).strong());
            if self.draft.is_none() && self.user.is_some() {
                let hidden = self.current.0.iter().filter(|i| !i.show).count();
                let label = if hidden == 0 {
                    "Customize".to_string()
                } else {
                    format!("Customize · {hidden} hidden")
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(label)
                        .on_hover_text("Choose and reorder your Overview sections")
                        .clicked()
                    {
                        self.draft = Some(self.current);
                    }
                });
            }
        });
    }

    pub(super) fn editor(&mut self, ui: &mut Ui) -> bool {
        if self.user.is_none() {
            return true;
        }
        if let Some(note) = self.notice {
            ui.colored_label(ui.visuals().warn_fg_color, note);
        }
        let Some(mut draft) = self.draft else {
            return false;
        };
        let mut cancel = false;
        let mut save = false;
        card(ui, |ui| {
            ui.heading("Customize Overview");
            ui.label(RichText::new(if self.file.is_some(){
                "Choose what to show and move your priorities to the top. Saved for your account on this PC."
            }else{
                "Choose what to show and move your priorities to the top. Changes last for this session."
            }).color(muted(ui)));
            ui.add_space(6.);
            let compact = ui.available_width() < 560.;
            let mut shift = None;
            for i in 0..draft.0.len() {
                let section = draft.0[i].section;
                ui.separator();
                let mut movement = 0;
                ui.push_id(section, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let name = RichText::new(section.name()).font(design::semibold(15.));
                        ui.checkbox(&mut draft.0[i].show, name)
                            .on_hover_text(section.description());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(i + 1 < draft.0.len(), egui::Button::new("Down"))
                                .on_hover_text(format!("Move {} down", section.name()))
                                .clicked()
                            {
                                movement = 1;
                            }
                            if ui
                                .add_enabled(i > 0, egui::Button::new("Up"))
                                .on_hover_text(format!("Move {} up", section.name()))
                                .clicked()
                            {
                                movement = -1;
                            }
                            if !compact {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(section.description())
                                            .color(muted(ui))
                                            .small(),
                                    )
                                    .truncate(),
                                );
                            }
                        });
                    });
                });
                if movement != 0 {
                    shift = Some((i, movement));
                }
            }
            if let Some((i, movement)) = shift {
                draft.shift(i, movement);
            }
            ui.separator();
            if self.save_failed {
                ui.colored_label(ui.visuals().warn_fg_color,
                    "Could not save the layout. Your previous layout is unchanged. Retry or cancel.");
            }
            if !draft.valid() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Keep at least one section visible.",
                );
            } else if !draft.visible().any(|s| s == Reviews) {
                ui.label("Hiding reviews leaves pending decisions in their original workspaces.");
            }
            let separate_reset = ui.available_width() < 420.;
            ui.horizontal_wrapped(|ui| {
                save = ui
                    .add_enabled_ui(draft.valid(), |ui| primary(ui, "Save layout"))
                    .inner;
                cancel = ui.button("Cancel").clicked();
                if !separate_reset && ui.button("Restore defaults").clicked() {
                    draft = LayoutOrder::default();
                }
            });
            if separate_reset && ui.button("Restore defaults").clicked() {
                draft = LayoutOrder::default();
            }
        });
        if cancel {
            self.save_failed = false;
        }
        self.draft = (!cancel).then_some(draft);
        if save {
            self.save();
        }
        true
    }

    #[cfg(feature = "qa-screenshot")]
    pub(super) fn preview(&mut self) {
        let mut custom = LayoutOrder::default();
        custom.shift(2, -1);
        custom.shift(1, -1);
        custom.0[1].show = false;
        match std::env::var("HRIS_PREVIEW_FORM").as_deref() {
            Ok("customize") => self.draft = Some(custom),
            Ok("personalized") => self.current = custom,
            _ => {}
        }
    }
}

fn pair(a: Section, b: Option<Section>, width: f32) -> bool {
    width >= 940.
        && matches!(
            (a, b),
            (Attendance, Some(Leave)) | (Leave, Some(Attendance))
        )
}

impl HrisApp {
    pub(super) fn overview_sections(
        &mut self,
        ui: &mut Ui,
        today: NaiveDate,
        attendance: usize,
        pending: usize,
    ) {
        let layout = self.overview_layout.current;
        let mut sections = layout.visible().peekable();
        while let Some(section) = sections.next() {
            if pair(section, sections.peek().copied(), ui.available_width()) {
                let next = sections.next().unwrap();
                let available = ui.available_width() - 16.;
                let left = available * if section == Attendance { 0.61 } else { 0.39 };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.;
                    for (s, w) in [(section, left), (next, available - left)] {
                        ui.allocate_ui_with_layout(
                            Vec2::new(w, 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.overview_section(ui, s, today, attendance, pending);
                            },
                        );
                    }
                });
            } else {
                self.overview_section(ui, section, today, attendance, pending);
            }
            if section != Totals {
                ui.add_space(12.);
            }
        }
    }

    fn overview_section(
        &mut self,
        ui: &mut Ui,
        section: Section,
        today: NaiveDate,
        attendance: usize,
        pending: usize,
    ) {
        ui.push_id(section, |ui| match section {
            Totals => self.overview_metrics(ui, today, attendance, pending),
            Reviews => self.overview_reviews(ui),
            Work => self.overview_my_work(ui),
            Attendance => self.overview_attendance_card(ui, today, attendance),
            Leave => self.overview_leave_card(ui, pending),
            Actions => self.overview_actions(ui),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn click(ctx: &egui::Context, state: &mut State, width: f32, text: &str) {
        let mut draw = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, 900.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    state.header(ui, "Overview");
                    state.editor(ui);
                    assert!(
                        ui.min_rect().right() <= width + 1.,
                        "Overflow at {width} for {text}"
                    );
                },
            );
            out.textures_delta.clear();
            out
        };
        drop(draw(vec![]));
        fn position(shape: &egui::epaint::Shape, text: &str) -> Option<egui::Pos2> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.job.text == text => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(|s| position(s, text)),
                _ => None,
            }
        }
        let output = draw(vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| position(&s.shape, text))
            .unwrap_or_else(|| panic!("Missing {text} at {width}"));
        drop(draw(vec![egui::Event::PointerMoved(pos)]));
        for pressed in [true, false] {
            drop(draw(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]));
        }
    }

    #[test]
    fn headless_editor_orders_hides_cancels_and_restores_on_compact_and_wide_screens() {
        for width in [400., 980.] {
            let ctx = egui::Context::default();
            configure_theme(&ctx);
            let mut state = State::default();
            state.sync_at(&DemoStore::new().data, None);
            let press = |s: &mut State, label: &str| click(&ctx, s, width, label);
            press(&mut state, "Customize");
            press(&mut state, "Down");
            press(&mut state, "Daily totals");
            press(&mut state, "Save layout");
            assert_eq!(state.current.0[0].section, Reviews);
            assert!(!state.current.0[1].show);
            press(&mut state, "Customize · 1 hidden");
            press(&mut state, "Restore defaults");
            assert_eq!(
                state.draft,
                Some(LayoutOrder::default()),
                "Failed restore at {width}"
            );
            press(&mut state, "Cancel");
            assert!(state.draft.is_none());
            assert!(!state.current.0[1].show);
            press(&mut state, "Customize · 1 hidden");
            press(&mut state, "Restore defaults");
            press(&mut state, "Save layout");
            assert_eq!(state.current, LayoutOrder::default());
        }
    }
    fn account() -> Snapshot {
        let mut data = DemoStore::new().data;
        data.mode = Mode::Supabase;
        data.access.user_id = Uuid::new_v4();
        data
    }
    fn modified() -> LayoutOrder {
        let mut layout = LayoutOrder::default();
        layout.0[0].show = false;
        layout.shift(2, -1);
        layout
    }
    #[test]
    fn default_order_and_wide_pairs_respect_the_visible_sequence() {
        assert_eq!(
            LayoutOrder::default().visible().collect::<Vec<_>>(),
            Section::ALL
        );
        assert_eq!(
            modified().visible().collect::<Vec<_>>(),
            [Work, Reviews, Attendance, Leave, Actions]
        );
        assert!(pair(Attendance, Some(Leave), 940.));
        assert!(pair(Leave, Some(Attendance), 970.));
        assert!(!pair(Leave, Some(Attendance), 938.));
        assert!(!pair(Attendance, Some(Work), 1000.));
        assert!(!pair(Leave, None, 1000.));
        let mut layout = modified();
        layout.shift(0, -1);
        layout.shift(5, 1);
        assert_eq!(layout, modified());
    }
    #[test]
    fn unsaved_or_empty_layout_cannot_replace_current_and_defaults_can_be_restored() {
        let mut state = State::default();
        let data = DemoStore::new().data;
        state.sync_at(&data, None);
        state.draft = Some(modified());
        state.sync_at(&data, None);
        assert_eq!(state.draft, Some(modified()));
        assert_eq!(state.current, LayoutOrder::default());
        state.save();
        assert_eq!(state.current, modified());
        let mut empty = modified();
        for item in &mut empty.0 {
            item.show = false;
        }
        state.draft = Some(empty);
        state.save();
        assert_eq!(state.current, modified());
        assert!(state.draft.is_some());
        state.draft = Some(LayoutOrder::default());
        state.save();
        assert_eq!(state.current, LayoutOrder::default());
    }
    #[test]
    fn files_contain_only_section_choices_and_are_isolated_by_account_and_company() {
        let mut data = account();
        let account = data.access.user_id;
        let company = data.company.id;
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let mut state = State::default();
        state.sync_at(&data, Some(&dir));
        state.draft = Some(modified());
        state.save();
        let file = state.file.clone().unwrap();
        let contents = fs::read_to_string(&file).unwrap();
        assert_eq!(contents, serde_json::to_string(&modified()).unwrap());
        assert!(!file.to_string_lossy().contains(&account.to_string()));
        assert!(!contents.contains(&company.to_string()));
        state.draft = Some(LayoutOrder::default());
        data.access.user_id = Uuid::new_v4();
        state.sync_at(&data, Some(&dir));
        assert!(state.draft.is_none());
        assert_eq!(state.current, LayoutOrder::default());
        data.access.user_id = account;
        data.company.id = Uuid::new_v4();
        data.access.company_id = data.company.id;
        state.sync_at(&data, Some(&dir));
        assert_eq!(state.current, LayoutOrder::default());
        data.company.id = company;
        data.access.company_id = company;
        let mut next = State::default();
        next.sync_at(&data, Some(&dir));
        assert_eq!(next.current, modified());
        next.draft = Some(LayoutOrder::default());
        next.save();
        assert_eq!(LayoutOrder::load(&file).unwrap(), LayoutOrder::default());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn invalid_duplicate_oversize_or_unknown_sections_recover_without_overwriting_on_read() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let data = account();
        let mut state = State::default();
        state.sync_at(&data, Some(&dir));
        let file = state.file.unwrap();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut invalid = modified();
        invalid.0[1] = invalid.0[2];
        for bytes in [
            serde_json::to_vec(&invalid).unwrap(),
            vec![0; 2049],
            b"[]".to_vec(),
            serde_json::to_string(&modified())
                .unwrap()
                .replace("work", "other")
                .into_bytes(),
        ] {
            fs::write(&file, &bytes).unwrap();
            let mut s = State::default();
            s.sync_at(&data, Some(&dir));
            assert_eq!(s.current, LayoutOrder::default());
            assert!(s.notice.is_some());
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn failed_save_preserves_previous_layout_and_draft() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let mut state = State::default();
        state.sync_at(&account(), Some(&dir));
        fs::write(&dir, b"blocked").unwrap();
        state.draft = Some(modified());
        state.save();
        assert!(state.save_failed);
        assert_eq!(state.current, LayoutOrder::default());
        assert_eq!(state.draft, Some(modified()));
        assert_eq!(fs::read(&dir).unwrap(), b"blocked");
        fs::remove_file(dir).unwrap();
    }
    #[test]
    fn demo_is_temporary_and_invalid_access_clears_state() {
        let mut data = DemoStore::new().data;
        let mut state = State::default();
        state.sync(&data);
        assert!(state.file.is_none());
        state.draft = Some(modified());
        state.save();
        assert_eq!(state.current, modified());
        state.sync(&Snapshot::signed_out());
        assert!(state.user.is_none() && state.draft.is_none());
        assert_eq!(state.current, LayoutOrder::default());
        data.access.role = Role::Employee;
        assert!(owner(&data).is_none());
        data.access.role = Role::Manager;
        assert!(owner(&data).is_some());
        data.access.company_id = Uuid::new_v4();
        assert!(owner(&data).is_none());
        let mut missing = account();
        missing.access.user_id = Uuid::nil();
        assert!(owner(&missing).is_none());
    }
}
