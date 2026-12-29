use super::*;
use crate::staff_roles::Capability;

#[derive(Default)]
pub(super) struct State {
    pub(super) search: String,
    pub(super) category: usize,
    pager: ListPager,
    walk: Walk,
}
const NAMES: [&str; 5] = ["All gaps", "Employment", "Contact", "Emergency", "Contract"];
struct Gaps<'a> {
    employee: &'a Employee,
    groups: Vec<(usize, ContactSection, Vec<&'static str>)>,
}
fn gaps(data: &Snapshot) -> Vec<Gaps<'_>> {
    if !crate::bulk::allowed(data) {
        return Vec::new();
    }
    let company = data.company.id;
    let contacts = data
        .contacts
        .iter()
        .filter(|v| v.company_id == company)
        .map(|v| (v.employee_id, v))
        .collect::<std::collections::HashMap<_, _>>();
    let documents = data.access.allows(Capability::PersonnelDocuments);
    let contracts = data
        .documents
        .iter()
        .filter(|d| {
            documents
                && d.company_id == company
                && !d.archived
                && d.state == DocumentState::Ready
                && d.details.category == DocumentCategory::Contract
        })
        .map(|d| d.employee_id)
        .collect::<std::collections::HashSet<_>>();
    let mut result = Vec::new();
    for e in data.active().filter(|e| e.company_id == company) {
        let mut groups = Vec::new();
        let mut add = |index, section, items: &[(bool, &'static str)]| {
            let labels = items
                .iter()
                .filter_map(|(missing, label)| missing.then_some(*label))
                .collect::<Vec<_>>();
            if !labels.is_empty() {
                groups.push((index, section, labels));
            }
        };
        add(
            1,
            ContactSection::Employment,
            &[
                (e.department.trim().is_empty(), "department"),
                (e.job_title.trim().is_empty(), "job title"),
                (e.joined_on.is_none(), "date joined"),
                (e.employment_type_id.is_none(), "employment type"),
                (e.work_location_id.is_none(), "work location"),
            ],
        );
        if data.access.can_read_contacts(e.id) {
            let c = contacts.get(&e.id);
            add(
                2,
                ContactSection::Contact,
                &[
                    (c.is_none_or(|c| c.phone.trim().is_empty()), "phone"),
                    (
                        c.is_none_or(|c| c.personal_email.trim().is_empty()),
                        "personal email",
                    ),
                    (c.is_none_or(|c| c.address.trim().is_empty()), "address"),
                ],
            );
            add(
                3,
                ContactSection::Emergency,
                &[
                    (c.is_none_or(|c| c.emergency_name.trim().is_empty()), "name"),
                    (
                        c.is_none_or(|c| c.emergency_relationship.trim().is_empty()),
                        "relationship",
                    ),
                    (
                        c.is_none_or(|c| {
                            c.emergency_phone.trim().is_empty()
                                && c.emergency_alternate_phone.trim().is_empty()
                        }),
                        "phone",
                    ),
                ],
            );
        }
        if documents {
            add(
                4,
                ContactSection::Documents,
                &[(!contracts.contains(&e.id), "no filed contract")],
            );
        }
        if !groups.is_empty() {
            result.push(Gaps {
                employee: e,
                groups,
            });
        }
    }
    result.sort_by_key(|g| (&g.employee.full_name, &g.employee.employee_code));
    result
}
// Freeze only the ordered IDs, never a second copy of personnel data.
#[derive(Default)]
struct Walk {
    ids: Vec<Uuid>,
    index: usize,
    preferred: Option<ContactSection>,
    waiting: Option<Uuid>,
}

impl State {
    fn matches(&self, row: &Gaps<'_>, query: &str) -> bool {
        (employee_identity_matches(row.employee, query)
            || row.employee.department.to_lowercase().contains(query))
            && (self.category == 0 || row.groups.iter().any(|(k, _, _)| *k == self.category))
    }

    pub(super) fn position(&self, id: Uuid) -> Option<(usize, usize)> {
        let w = &self.walk;
        (w.ids.get(w.index) == Some(&id)).then_some((w.index + 1, w.ids.len()))
    }

    fn begin(&mut self, rows: &[Gaps<'_>], id: Uuid, tab: ContactSection) {
        if let Some(index) = rows.iter().position(|g| g.employee.id == id) {
            self.walk = Walk {
                ids: rows.iter().map(|g| g.employee.id).collect(),
                index,
                preferred: Some(tab),
                waiting: None,
            };
        }
    }

    pub(super) fn submitted(&mut self, id: Uuid) {
        if self.position(id).is_some() {
            self.walk.waiting = Some(id);
        }
    }

    pub(super) fn reply(&mut self, saved: Option<Uuid>) -> bool {
        self.walk
            .waiting
            .take()
            .is_some_and(|id| saved == Some(id) && self.position(id).is_some())
    }

    fn step(&mut self, data: &Snapshot, id: Uuid, forward: bool) -> Option<(Uuid, ContactSection)> {
        self.position(id)?;
        let query = self.search.trim().to_lowercase();
        let mut rows = gaps(data);
        rows.retain(|r| self.matches(r, &query));
        let by_id: std::collections::HashMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, g)| (g.employee.id, (i, g)))
            .collect();
        let w = &mut self.walk;
        let mut index = w.index;
        loop {
            index = if forward {
                index.checked_add(1)?
            } else {
                index.checked_sub(1)?
            };
            let next = *w.ids.get(index)?;
            let Some((row_index, row)) = by_id.get(&next) else {
                continue;
            };
            let tab = row
                .groups
                .iter()
                .find(|(k, tab, _)| {
                    if self.category == 0 {
                        Some(*tab) == w.preferred
                    } else {
                        *k == self.category
                    }
                })
                .or_else(|| row.groups.first())?
                .1;
            w.index = index;
            self.pager.page = row_index / LIST_PAGE_SIZE;
            return Some((next, tab));
        }
    }
}

impl HrisApp {
    pub(super) fn step_missing(&mut self, id: Uuid, forward: bool) {
        let Some(state) = self.completeness.as_mut() else {
            return;
        };
        if let Some((next, tab)) = state.step(&self.data, id, forward) {
            self.open_employee(next);
            self.contacts_section = tab;
        } else {
            self.employee_form = None;
            self.contacts_form = None;
            self.employee_review = None;
            self.notice = Some((
                if forward {
                    "End of this review. Any remaining gaps are listed below."
                } else {
                    "No earlier matching records remain."
                }
                .into(),
                false,
            ));
        }
    }
}

#[cfg(feature = "qa-screenshot")]
impl HrisApp {
    pub(super) fn preview_missing(&mut self) {
        if self.data.mode != Mode::Demo {
            return;
        }
        let mut state = State::default();
        let rows = gaps(&self.data);
        if let Some(row) = rows.get(1) {
            let id = row.employee.id;
            let tab = row
                .groups
                .iter()
                .find(|(k, _, _)| *k == 3)
                .unwrap_or(&row.groups[0])
                .1;
            state.begin(&rows, id, tab);
            self.completeness = Some(state);
            self.open_employee(id);
            self.contacts_section = tab;
        }
    }
}

impl HrisApp {
    pub(super) fn completeness_panel(&mut self, ui: &mut Ui) {
        let Some(mut state) = self.completeness.take() else {
            return;
        };
        if !crate::bulk::allowed(&self.data) {
            return;
        }
        let mut back = false;
        let mut open = None;
        let mut rows = gaps(&self.data);
        let total = self
            .data
            .active()
            .filter(|e| e.company_id == self.data.company.id)
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.heading("Missing details");
            if ui.button("Directory").clicked() {
                back = true;
            }
        });
        ui.label(format!(
            "{} of {total} active employees have gaps. These checks are optional.",
            rows.len()
        ));
        let docs = self.data.access.allows(Capability::PersonnelDocuments);
        if docs {
            ui.weak("A filed contract means a completed, unarchived upload. Dates and contents are not assessed.");
        }
        let previous = (state.search.clone(), state.category);
        ui.horizontal_wrapped(|ui| {
            for (i, name) in NAMES.iter().enumerate() {
                if i == 4 && !docs {
                    continue;
                }
                let n = rows
                    .iter()
                    .filter(|g| i == 0 || g.groups.iter().any(|(k, _, _)| *k == i))
                    .count();
                ui.selectable_value(&mut state.category, i, format!("{name} · {n}"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text("Name, code or department")
                    .desired_width(270.0),
            );
            if ui.button("Clear filters").clicked() {
                state.category = 0;
                state.search.clear();
            }
        });
        if previous != (state.search.clone(), state.category) {
            state.pager.page = 0;
        }
        let q = state.search.trim().to_lowercase();
        rows.retain(|g| state.matches(g, &q));
        if let Some(first) = rows.first() {
            ui.horizontal_wrapped(|ui| {
                if primary(ui, "Review in order") {
                    let tab = first
                        .groups
                        .iter()
                        .find(|(k, _, _)| state.category == 0 || *k == state.category)
                        .unwrap()
                        .1;
                    open = Some((first.employee.id, tab));
                    state.pager.page = 0;
                }
                ui.weak(format!("{} matching employees", rows.len()));
            });
        }
        state.pager.controls(ui, rows.len(), "employees");
        if rows.is_empty() {
            ui.label("No missing details match this view.");
        }
        for g in &rows[state.pager.range(rows.len())] {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong(crate::bulk::person(g.employee));
                ui.weak(&g.employee.department);
            });
            for (k, tab, labels) in &g.groups {
                if state.category != 0 && state.category != *k {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(format!("{} →", NAMES[*k])).clicked() {
                        open = Some((g.employee.id, *tab));
                    }
                    ui.label(labels.join(", "));
                });
            }
        }
        if let Some((id, tab)) = open {
            state.begin(&rows, id, tab);
        }
        if !back {
            self.completeness = Some(state);
        }
        if let Some((id, tab)) = open {
            self.open_employee(id);
            self.contacts_section = tab;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk_uses_the_filtered_order_and_skips_records_outside_the_current_scope() {
        let mut data = DemoStore::new().data;
        let mut s = State {
            category: 3,
            search: "team".into(),
            ..Default::default()
        };
        for e in &mut data.employees {
            e.department = "Team".into();
        }
        let mut rows = gaps(&data);
        rows.retain(|r| s.matches(r, "team"));
        s.begin(&rows, rows[0].employee.id, ContactSection::Emergency);
        let ids = s.walk.ids.clone();
        assert!(ids.len() >= 5);
        let find = |id| data.employees.iter().position(|e| e.id == id).unwrap();
        let (a, b, c, d) = (find(ids[1]), find(ids[2]), find(ids[3]), find(ids[4]));
        data.employees[a].department = "Other".into();
        data.employees[b].status = EmployeeStatus::Archived;
        data.employees[c].company_id = Uuid::new_v4();
        data.employees[d].full_name = "AAA reordered".into();
        assert!(s.step(&data, ids[0], true) == Some((ids[4], ContactSection::Emergency)));
        assert!(s.step(&data, ids[4], false) == Some((ids[0], ContactSection::Emergency)));
        data.access.role = Role::Manager;
        assert!(s.step(&data, ids[0], true).is_none());
    }

    #[test]
    fn save_waits_for_the_matching_success_and_retains_an_invalid_edit() {
        let ctx = egui::Context::default();
        let mut app = HrisApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        assert!(app.data.mode == Mode::Demo);
        app.page = Page::Employees;
        let rows = gaps(&app.data);
        let first = rows[0].employee.id;
        let second = rows[1].employee.id;
        let mut s = State::default();
        s.begin(&rows, first, ContactSection::Employment);
        app.completeness = Some(s);
        app.open_employee(first);
        let mut d = app.employee_form.clone().unwrap();
        let c = app.contacts_form.clone().unwrap();
        let initial = d.employee_code.clone();
        for valid in [false, true] {
            d.employee_code = if valid {
                initial.clone()
            } else {
                app.data
                    .employees
                    .iter()
                    .find(|e| e.id == second)
                    .unwrap()
                    .employee_code
                    .clone()
            };
            d.job_title = "Test coordinator".into();
            app.employee_form = Some(d.clone());
            app.prepare_review(&d, &c, None, true);
            assert!(!app.busy && app.employee_review.is_some());
            app.review_with(&ctx, |_| Some(true));
            assert!(app.busy && app.employee_form.as_ref() == Some(&d));
            let start = std::time::Instant::now();
            while app.busy && start.elapsed() < std::time::Duration::from_secs(5) {
                app.receive(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(!app.busy);
            if !valid {
                assert!(app.employee_form.as_ref() == Some(&d));
                assert!(app.notice.as_ref().is_some_and(|(_, err)| *err));
                assert!(app.completeness.as_ref().unwrap().walk.waiting.is_none());
            }
        }
        assert_eq!(app.employee_form.as_ref().unwrap().id, Some(second));
        assert_eq!(
            app.data
                .employees
                .iter()
                .find(|e| e.id == first)
                .unwrap()
                .job_title,
            "Test coordinator"
        );
        assert_eq!(app.contacts_form.as_ref().unwrap().employee_id, second);
        assert!(app.completeness.as_ref().unwrap().walk.waiting.is_none());
    }

    #[test]
    fn scope_and_missing_fields() {
        let mut data = DemoStore::new().data;
        let rows = gaps(&data);
        assert_eq!(rows.len(), 7);
        assert!(rows.iter().any(|g| {
            g.employee.id == Uuid::from_u128(106)
                && g.groups
                    .iter()
                    .any(|(i, _, v)| *i == 1 && v.contains(&"employment type"))
        }));
        data.employees[0].company_id = Uuid::new_v4();
        assert_eq!(gaps(&data).len(), 6);
        data.access.role = Role::Manager;
        assert!(gaps(&data).is_empty());
    }
    #[test]
    fn checks_empty_values_and_alternate_phone() {
        let mut data = DemoStore::new().data;
        let id = data.contacts[0].employee_id;
        let has = |s: &Snapshot, k| {
            gaps(s)
                .iter()
                .any(|g| g.employee.id == id && g.groups.iter().any(|(i, _, _)| *i == k))
        };
        data.contacts[0].emergency_phone.clear();
        data.contacts[0].emergency_alternate_phone = "0000".into();
        assert!(!has(&data, 3));
        data.contacts[0].emergency_name = "  ".into();
        assert!(has(&data, 3));
        data.contacts[0].company_id = Uuid::new_v4();
        assert!(has(&data, 2));
    }
    #[test]
    fn only_filed_current_company_contract_counts() {
        let mut data = DemoStore::new().data;
        let id = data.contacts[0].employee_id;
        let missing = |s: &Snapshot| {
            gaps(s)
                .iter()
                .any(|g| g.employee.id == id && g.groups.iter().any(|(i, _, _)| *i == 4))
        };
        let now = chrono::Utc::now();
        data.documents.push(documents::EmployeeDocument {
            id: Uuid::new_v4(),
            company_id: data.company.id,
            employee_id: id,
            details: documents::DocumentDetails {
                category: DocumentCategory::Contract,
                title: "Sample".into(),
                notes: String::new(),
                issued_on: None,
                expires_on: None,
                contract_start: None,
                contract_end: None,
            },
            original_filename: "test.pdf".into(),
            mime_type: "application/pdf".into(),
            byte_size: 10,
            sha256: String::new(),
            object_name: String::new(),
            state: DocumentState::Pending,
            archived: false,
            revision: 1,
            created_by: data.access.user_id,
            created_by_name: "HR".into(),
            created_at: now,
            updated_at: now,
        });
        assert!(missing(&data));
        data.documents[0].state = DocumentState::Ready;
        assert!(!missing(&data));
        data.documents[0].archived = true;
        assert!(missing(&data));
        data.documents[0].archived = false;
        data.documents[0].company_id = Uuid::new_v4();
        assert!(missing(&data));
    }
}
