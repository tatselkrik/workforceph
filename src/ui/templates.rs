//! Draft wording only. No records, permissions, dates or assignments are copied.
use super::*;
use crate::services::Category;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Task,
    Interview,
    Request,
}

struct Wording {
    title: String,
    body: String,
    category: Option<Category>,
}

const STARTERS: usize = 4;

impl Kind {
    fn starters(self) -> [Wording; STARTERS] {
        use Category::*;
        let entries = match self {
            Self::Task => [
                (
                    "Prepare workstation",
                    "Check equipment, network access and required software. Arrange a handover and record any missing items.",
                    None,
                ),
                (
                    "Set up team introductions",
                    "Arrange a welcome with the team and introduce the new hire to their point of contact for first-week questions.",
                    None,
                ),
                (
                    "Review access permissions",
                    "Confirm the access needed for the role with the manager. Test the approved tools and report missing permissions.",
                    None,
                ),
                (
                    "First-week check-in",
                    "Ask what is going well, identify blockers and agree on a follow-up for any open questions.",
                    None,
                ),
            ],
            Self::Interview => [
                (
                    "Initial screening",
                    "Discuss the role, ask about relevant experience and confirm availability. Leave time for the candidate’s questions.",
                    None,
                ),
                (
                    "Work sample review",
                    "Ask the candidate to explain their approach to the sample task. Discuss one trade-off and how they checked the result.",
                    None,
                ),
                (
                    "Team interview",
                    "Ask for an example of working through a team disagreement. Explore the candidate’s contribution and the outcome.",
                    None,
                ),
                (
                    "Final interview",
                    "Review the main responsibilities, clarify outstanding questions and explain the next steps in the hiring process.",
                    None,
                ),
            ],
            Self::Request => [
                (
                    "Certificate of employment",
                    "Please issue a certificate of employment with my job title and employment dates. Let me know how to collect it.",
                    Some(EmploymentDocument),
                ),
                (
                    "Update employee details",
                    "Please advise which supporting documents are needed to update my employee record and where I can submit them securely.",
                    Some(InformationUpdate),
                ),
                (
                    "Benefits enrollment",
                    "Please confirm the enrollment period, eligibility requirements and steps to enroll a dependent.",
                    Some(BenefitsQuestion),
                ),
                (
                    "Request an HR appointment",
                    "Please let me know the available times for an appointment with HR and how I can confirm a slot.",
                    Some(GeneralSupport),
                ),
            ],
        };
        entries.map(|(title, body, category)| Wording {
            title: title.into(),
            body: body.into(),
            category,
        })
    }
}

struct Draft<'a> {
    id: Uuid,
    title: &'a mut String,
    body: &'a mut String,
    category: Option<&'a mut Category>,
}

impl Draft<'_> {
    fn has_edits(&self, kind: Kind) -> bool {
        !(self.title.is_empty() || (kind == Kind::Interview && self.title == "Interview"))
            || !self.body.is_empty()
            || self
                .category
                .as_deref()
                .is_some_and(|c| *c != Category::GeneralSupport)
    }

    fn wording(&self) -> Wording {
        Wording {
            title: self.title.trim().into(),
            body: self.body.trim().into(),
            category: self.category.as_deref().copied(),
        }
    }

    fn apply(&mut self, item: &Wording) {
        self.title.clone_from(&item.title);
        self.body.clone_from(&item.body);
        if let (Some(dst), Some(src)) = (self.category.as_deref_mut(), item.category) {
            *dst = src;
        }
    }
}

#[derive(Default)]
pub(super) struct Library {
    tasks: Picker,
    interviews: Picker,
    requests: Picker,
}
impl Library {
    pub(super) fn sync(&mut self, old: &Snapshot, new: &Snapshot) {
        if old.access != new.access
            || old.mode != new.mode
            || old.company.id != new.company.id
            || old.workspaces.enabled != new.workspaces.enabled
            || !search_index::available(new)
        {
            *self = Self::default();
        }
    }

    pub(super) fn task(&mut self, ui: &mut Ui, d: &mut crate::onboarding::TaskDraft) {
        if d.original.is_none() {
            self.tasks.show(
                ui,
                Kind::Task,
                Draft {
                    id: d.id,
                    title: &mut d.title,
                    body: &mut d.instructions,
                    category: None,
                },
            );
        }
    }

    pub(super) fn interview(&mut self, ui: &mut Ui, d: &mut crate::recruiting::InterviewDraft) {
        if d.original.is_none() {
            self.interviews.show(
                ui,
                Kind::Interview,
                Draft {
                    id: d.id,
                    title: &mut d.title,
                    body: &mut d.brief,
                    category: None,
                },
            );
        }
    }

    pub(super) fn request(
        &mut self,
        ui: &mut Ui,
        id: Uuid,
        title: &mut String,
        body: &mut String,
        category: &mut Category,
    ) {
        self.requests.show(
            ui,
            Kind::Request,
            Draft {
                id,
                title,
                body,
                category: Some(category),
            },
        );
    }
}

#[derive(Default)]
struct Picker {
    draft_id: Option<Uuid>,
    selection: Option<usize>,
    keeping: bool,
    saved: Vec<Wording>,
}

impl Picker {
    fn check(&self, item: &Wording) -> Result<(), &'static str> {
        if self.saved.len() >= 10 {
            return Err("Remove a session template to keep another.");
        }
        if !(3..=120).contains(&item.title.chars().count())
            || item.title.chars().any(char::is_control)
        {
            return Err("Use a title of 3–120 characters.");
        }
        if !(3..=1000).contains(&item.body.chars().count())
            || item.body.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err("Use 3–1,000 characters for the template text.");
        }
        if self
            .saved
            .iter()
            .any(|s| s.title.to_lowercase() == item.title.to_lowercase())
        {
            return Err("A session template already has this title.");
        }
        Ok(())
    }

    fn show(&mut self, ui: &mut Ui, kind: Kind, mut draft: Draft<'_>) {
        if self.draft_id != Some(draft.id) {
            self.draft_id = Some(draft.id);
            self.selection = None;
            self.keeping = false;
            #[cfg(feature = "qa-screenshot")]
            if std::env::var("HRIS_PREVIEW_FORM").is_ok_and(|name| name.ends_with("-templates")) {
                self.selection = Some(0);
            }
        }
        ui.push_id(("draft-templates", draft.id), |ui| {
            self.controls(ui, kind, &mut draft)
        });
    }

    fn controls(&mut self, ui: &mut Ui, kind: Kind, draft: &mut Draft<'_>) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.selection.is_some(), "Templates")
                .clicked()
            {
                self.selection = self.selection.is_none().then_some(0);
                self.keeping = false;
            }
            if ui
                .selectable_label(self.keeping, "Keep as template")
                .clicked()
            {
                self.keeping = !self.keeping;
                self.selection = None;
            }
        });
        if self.keeping {
            Frame::group(ui.style()).show(ui, |ui| self.keep(ui, draft.wording()));
        } else if let Some(index) = self.selection {
            Frame::group(ui.style()).show(ui, |ui| self.preview(ui, kind, draft, index));
        }
    }

    fn keep(&mut self, ui: &mut Ui, item: Wording) {
        ui.label("Keep only generic wording without names or personal details. Session templates clear on sign-out or exit.");
        let result = self.check(&item);
        if let Err(err) = result {
            ui.label(RichText::new(err).small().color(muted(ui)));
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(result.is_ok(), egui::Button::new("Keep for this session"))
                .clicked()
            {
                self.selection = Some(STARTERS + self.saved.len());
                self.saved.push(item);
                self.keeping = false;
            }
            if ui.button("Go back").clicked() {
                self.keeping = false;
            }
        });
    }

    fn preview(&mut self, ui: &mut Ui, kind: Kind, draft: &mut Draft<'_>, mut index: usize) {
        let starters = kind.starters();
        ui.horizontal_wrapped(|ui| {
            for (i, t) in starters.iter().enumerate() {
                ui.selectable_value(&mut index, i, &t.title);
            }
        });
        if !self.saved.is_empty() {
            ui.label(RichText::new("This session").small().color(muted(ui)));
            for (i, t) in self.saved.iter().enumerate() {
                ui.selectable_value(&mut index, i + STARTERS, &t.title);
            }
        }
        self.selection = Some(index);
        let Some(item) = starters.iter().chain(&self.saved).nth(index) else {
            self.selection = None;
            return;
        };
        ui.separator();
        if let Some(category) = item.category {
            ui.strong(category.label());
        }
        ui.label(&item.body);
        let changed = draft.has_edits(kind);
        if changed {
            let note = match kind {
                Kind::Request => "Replaces the title, message and category.",
                Kind::Interview => "Replaces the title and brief.",
                Kind::Task => "Replaces the title and instructions.",
            };
            ui.label(RichText::new(note).small().color(muted(ui)));
        }
        let personal = index.checked_sub(STARTERS);
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if changed {
                    "Replace wording"
                } else {
                    "Apply template"
                })
                .clicked()
            {
                draft.apply(item);
                self.selection = None;
            }
            if ui.button("Close preview").clicked() {
                self.selection = None;
            }
            if personal.is_some() {
                remove = ui.button("Remove template").clicked();
            }
        });
        if remove && let Some(i) = personal {
            self.saved.remove(i);
            self.selection = Some(0);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, epaint::Shape};

    fn position(shape: &Shape, text: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(t) if t.galley.job.text == text => Some(t.pos + t.galley.size() * 0.5),
            Shape::Vec(shapes) => shapes.iter().find_map(|s| position(s, text)),
            _ => None,
        }
    }

    fn click(ctx: &egui::Context, width: f32, label: &str, mut render: impl FnMut(&mut Ui)) {
        let mut draw = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        Pos2::ZERO,
                        Vec2::new(width, 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    render(ui);
                    assert!(
                        ui.min_rect().right() <= width + 1.,
                        "Overflow for {label} at {width}"
                    );
                },
            );
            out.textures_delta.clear();
            out
        };
        drop(draw(vec![]));
        let pos = draw(vec![])
            .shapes
            .iter()
            .find_map(|s| position(&s.shape, label))
            .unwrap_or_else(|| panic!("Missing {label} at {width}"));
        drop(draw(vec![Event::PointerMoved(pos)]));
        for pressed in [true, false] {
            drop(draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]));
        }
    }

    #[test]
    fn previews_preserve_task_text_and_replacement_preserves_context() {
        for width in [360., 960.] {
            let ctx = egui::Context::default();
            configure_theme(&ctx);
            let mut lib = Library::default();
            let case = Uuid::new_v4();
            let staff = Uuid::new_v4();
            let mut d = crate::onboarding::TaskDraft::new(case);
            d.title = "Written title".into();
            d.instructions = "Original instructions".into();
            d.assigned_employee_id = Some(staff);
            d.required = false;
            d.due_on = "2027-01-05".into();
            let original = (
                d.id,
                d.case_id,
                d.assigned_employee_id,
                d.required,
                d.due_on.clone(),
                d.reason.clone(),
            );
            for label in ["Templates", "First-week check-in", "Close preview"] {
                click(&ctx, width, label, |ui| lib.task(ui, &mut d));
            }
            assert_eq!(d.title, "Written title");
            assert_eq!(d.instructions, "Original instructions");
            for label in ["Templates", "Review access permissions", "Replace wording"] {
                click(&ctx, width, label, |ui| lib.task(ui, &mut d));
            }
            assert_eq!(d.title, "Review access permissions");
            assert_eq!(d.instructions, Kind::Task.starters()[2].body);
            assert_eq!(
                original,
                (
                    d.id,
                    d.case_id,
                    d.assigned_employee_id,
                    d.required,
                    d.due_on,
                    d.reason
                )
            );
        }
    }

    #[test]
    fn interview_template_leaves_applicant_people_meeting_and_times_unchanged() {
        let ctx = egui::Context::default();
        configure_theme(&ctx);
        let mut lib = Library::default();
        let mut d = crate::recruiting::InterviewDraft::new(&DemoStore::new().data, Uuid::new_v4());
        d.interviewer = Some(Uuid::new_v4());
        d.location = "Room 1".into();
        d.start = "13:00".into();
        d.end = "14:00".into();
        let original = d.clone();
        for label in ["Templates", "Team interview", "Apply template"] {
            click(&ctx, 380., label, |ui| lib.interview(ui, &mut d));
        }
        assert_eq!(d.title, "Team interview");
        assert_eq!(d.brief, Kind::Interview.starters()[2].body);
        assert_eq!(
            (
                d.id,
                d.applicant_id,
                d.interviewer,
                d.location,
                d.date,
                d.start,
                d.end,
                d.reason
            ),
            (
                original.id,
                original.applicant_id,
                original.interviewer,
                original.location,
                original.date,
                original.start,
                original.end,
                original.reason
            )
        );
    }

    #[test]
    fn request_category_and_session_wording_transfer_only_on_explicit_apply() {
        let ctx = egui::Context::default();
        configure_theme(&ctx);
        let mut lib = Library::default();
        let mut id = Uuid::new_v4();
        let (mut title, mut body, mut category) =
            (String::new(), String::new(), Category::GeneralSupport);
        macro_rules! press {
            ($($label:expr),+)=>{$(click(&ctx,360.,$label,|ui|lib.request(ui,id,&mut title,&mut body,&mut category));)+}
        }
        press!("Templates", "Benefits enrollment", "Apply template");
        assert_eq!(category, Category::BenefitsQuestion);
        title = "Enrollment dates".into();
        body = "Please confirm the deadline.".into();
        press!("Keep as template", "Go back");
        assert!(lib.requests.saved.is_empty());
        press!("Keep as template", "Keep for this session");
        assert_eq!(lib.requests.saved.len(), 1);
        assert!(lib.tasks.saved.is_empty() && lib.interviews.saved.is_empty());
        id = Uuid::new_v4();
        title.clear();
        body.clear();
        category = Category::InformationUpdate;
        press!("Templates", "Enrollment dates", "Close preview");
        assert_eq!(category, Category::InformationUpdate);
        assert!(title.is_empty() && body.is_empty());
        press!("Templates", "Enrollment dates", "Replace wording");
        assert_eq!(category, Category::BenefitsQuestion);
        assert_eq!(title, "Enrollment dates");
        assert_eq!(body, "Please confirm the deadline.");
        press!("Templates", "Enrollment dates", "Remove template");
        assert!(lib.requests.saved.is_empty());
        assert_eq!(title, "Enrollment dates");
    }

    #[test]
    fn session_clears_on_signout_access_or_company_change_and_survives_refresh() {
        let data = DemoStore::new().data;
        for change in 0..4 {
            let mut lib = Library::default();
            lib.interviews
                .saved
                .push(Kind::Interview.starters().into_iter().next().unwrap());
            lib.sync(&data, &data);
            assert_eq!(lib.interviews.saved.len(), 1);
            let mut after = data.clone();
            match change {
                0 => after.mode = Mode::SignedOut,
                1 => after.access.user_id = Uuid::new_v4(),
                2 => after.company.id = Uuid::new_v4(),
                _ => after.access.role = Role::Manager,
            }
            lib.sync(&data, &after);
            assert!(lib.interviews.saved.is_empty());
        }
    }

    #[test]
    fn starter_and_personal_templates_are_bounded_and_unique() {
        for kind in [Kind::Task, Kind::Interview, Kind::Request] {
            let mut picker = Picker::default();
            for item in kind.starters() {
                assert_eq!(item.category.is_some(), kind == Kind::Request);
                assert!(picker.check(&item).is_ok());
                picker.saved.push(item);
            }
            let mut item = kind.starters().into_iter().next().unwrap();
            item.title.make_ascii_uppercase();
            assert!(picker.check(&item).is_err());
            item.title = "Distinct title".into();
            item.body = "a".repeat(1001);
            assert!(picker.check(&item).is_err());
            item.body = "Safe text".into();
            assert!(picker.check(&item).is_ok());
            while picker.saved.len() < 10 {
                picker
                    .saved
                    .push(kind.starters().into_iter().next().unwrap());
            }
            assert!(picker.check(&item).is_err());
        }
    }
}
