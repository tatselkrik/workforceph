//! Confirmation is local, transient and limited to the active employee editor.
//! Rebuild the comparison before submission. Never copy a password into it.
use super::*;

#[derive(PartialEq, Eq)]
struct Change {
    field: &'static str,
    before: String,
    after: String,
}

#[derive(PartialEq, Eq)]
pub(super) struct Review {
    id: Uuid,
    person: String,
    changes: Vec<Change>,
    advance: bool,
}

fn manager(data: &Snapshot, id: Option<Uuid>) -> String {
    let Some(id) = id else {
        return String::new();
    };
    data.employees
        .iter()
        .find(|e| e.id == id && search_index::employee_visible(data, e))
        .map(crate::bulk::person)
        .unwrap_or_else(|| "Unavailable".into())
}

fn compare(
    data: &Snapshot,
    draft: &EmployeeDraft,
    contacts: &EmployeeContacts,
    role: Option<&AccountDraft>,
    advance: bool,
) -> anyhow::Result<Review> {
    use anyhow::{Context, ensure};
    let id = draft.id.context("Choose an existing employee.")?;
    let company = data.company.id;
    ensure!(
        crate::bulk::allowed(data)
            && data.access.can_read_contacts(id)
            && contacts.company_id == company
            && contacts.employee_id == id,
        "You no longer have access to edit this employee."
    );
    let old = data
        .employees
        .iter()
        .find(|e| e.id == id && e.company_id == company)
        .context("This employee is no longer available.")?;
    let new = draft.employee(company)?;
    crate::employment::validate_assignments(data, &new)?;
    let original = data
        .contacts
        .iter()
        .find(|c| c.employee_id == id && c.company_id == company)
        .cloned()
        .unwrap_or_else(|| EmployeeContacts::empty(company, id));
    let next = contacts.normalized()?;
    let mut changes = Vec::new();
    let mut add = |field, before: &str, after: &str| {
        if before != after {
            changes.push(Change {
                field,
                before: before.to_owned(),
                after: after.to_owned(),
            });
        }
    };
    add("Employee code", &old.employee_code, &new.employee_code);
    add("Full name", &old.full_name, &new.full_name);
    add("Department", &old.department, &new.department);
    add("Job title", &old.job_title, &new.job_title);
    add("Date joined", &directory_start(old), &directory_start(&new));
    for kind in EmploymentKind::ALL {
        let a = kind.assignment(old);
        let b = kind.assignment(&new);
        if a != b {
            let before = kind.display(data, a);
            let after = kind.display(data, b);
            ensure!(
                before != after,
                "Choose a distinguishable {} before saving.",
                kind.label().to_lowercase()
            );
            add(kind.label(), &before, &after);
        }
    }
    if old.reports_to != new.reports_to {
        let a = manager(data, old.reports_to);
        let b = manager(data, new.reports_to);
        ensure!(a != b, "Check the reporting manager before saving.");
        add("Reports to", &a, &b);
    }
    add(
        "Annual leave",
        &format!("{} days", old.annual_leave_days),
        &format!("{} days", new.annual_leave_days),
    );
    add("Status", old.status.label(), new.status.label());
    add("Phone", &original.phone, &next.phone);
    add(
        "Personal email",
        &original.personal_email,
        &next.personal_email,
    );
    add("Address", &original.address, &next.address);
    add(
        "Emergency contact",
        &original.emergency_name,
        &next.emergency_name,
    );
    add(
        "Relationship",
        &original.emergency_relationship,
        &next.emergency_relationship,
    );
    add(
        "Emergency phone",
        &original.emergency_phone,
        &next.emergency_phone,
    );
    add(
        "Alternate phone",
        &original.emergency_alternate_phone,
        &next.emergency_alternate_phone,
    );
    if let Some(r) = role {
        ensure!(
            !advance && data.access.role.manages_accounts(),
            "Finish the staff access change separately."
        );
        let account = data.accounts.iter().find(|a| a.employee_id == Some(id));
        ensure!(
            account.map(|a| a.user_id) == r.user_id,
            "Staff access has changed. Reopen this record."
        );
        let enabled = |v: bool| if v { "Enabled" } else { "Disabled" };
        add(
            "Sign-in email",
            account.map_or("", |a| a.email.as_str()),
            r.email.trim(),
        );
        add(
            "Desktop role",
            account.map_or("", |a| a.role.label()),
            r.role.label(),
        );
        add(
            "Sign-in access",
            account.map_or("", |a| enabled(a.active)),
            enabled(r.active),
        );
    }
    ensure!(!changes.is_empty(), "No changes to save.");
    Ok(Review {
        id,
        person: crate::bulk::person(old),
        changes,
        advance,
    })
}

fn cell(ui: &mut Ui, text: &str, empty: &str, highlight: bool) {
    if text.is_empty() {
        ui.weak(empty);
    } else {
        let value = RichText::new(text);
        ui.add(egui::Label::new(if highlight { value.strong() } else { value }).wrap());
    }
}

impl Review {
    fn show(&self, ctx: &egui::Context) -> Option<bool> {
        let response = egui::Modal::new(egui::Id::unique("review-employee-changes"))
            .frame(Frame::window(&ctx.global_style()).inner_margin(18))
            .show(ctx, |ui| {
                let width = (ctx.content_rect().width() - 72.).clamp(250., 680.);
                ui.set_width(width);
                ui.heading("Review employee changes");
                ui.label(&self.person);
                let wide = width >= 510.;
                ui.add_space(6.);
                if wide {
                    ui.columns(3, |cols| {
                        for (c, name) in cols.iter_mut().zip(["Field", "Previous", "New"]) {
                            c.strong(name);
                        }
                    });
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(("changes", self.id))
                    .max_height((ctx.content_rect().height() - 270.).max(86.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, c) in self.changes.iter().enumerate() {
                            if i > 0 {
                                ui.separator();
                            }
                            if wide {
                                ui.columns(3, |cols| {
                                    cols[0].label(c.field);
                                    cell(&mut cols[1], &c.before, "Not set", false);
                                    cell(&mut cols[2], &c.after, "Cleared", true);
                                });
                            } else {
                                ui.strong(c.field);
                                ui.small("Previous");
                                cell(ui, &c.before, "Not set", false);
                                ui.small("New");
                                cell(ui, &c.after, "Cleared", true);
                            }
                        }
                    });
                ui.separator();
                if self.advance {
                    ui.small("After saving, continue to the next matching employee.");
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Back to editing").clicked() {
                        return Some(false);
                    }
                    if primary(
                        ui,
                        if self.advance {
                            "Confirm & next"
                        } else {
                            "Confirm changes"
                        },
                    ) {
                        return Some(true);
                    }
                    None
                })
                .inner
            });
        if response.should_close() {
            Some(false)
        } else {
            response.inner
        }
    }
}

impl HrisApp {
    pub(super) fn prepare_review(
        &mut self,
        draft: &EmployeeDraft,
        contacts: &EmployeeContacts,
        role: Option<&AccountDraft>,
        advance: bool,
    ) {
        self.notice = None;
        match compare(&self.data, draft, contacts, role, advance) {
            Ok(review) => self.employee_review = Some(review),
            Err(e) => self.notice = Some((e.to_string(), true)),
        }
    }

    pub(super) fn show_employee_review(&mut self, ctx: &egui::Context) {
        self.review_with(ctx, |review| review.show(ctx));
    }

    pub(super) fn review_with(
        &mut self,
        ctx: &egui::Context,
        show: impl FnOnce(&Review) -> Option<bool>,
    ) {
        let Some(review) = self.employee_review.take() else {
            return;
        };
        if self.busy
            || !self.employee_record_visible()
            || self.document_form.is_some()
            || self.staff_roles_state.has_draft()
            || self.staff_provision_state.has_draft()
        {
            return;
        }
        let (Some(draft), Some(contacts)) =
            (self.employee_form.as_ref(), self.contacts_form.as_ref())
        else {
            return;
        };
        if compare(
            &self.data,
            draft,
            contacts,
            self.account_form.as_ref(),
            review.advance,
        )
        .ok()
        .as_ref()
            != Some(&review)
            || (review.advance
                && self
                    .completeness
                    .as_ref()
                    .and_then(|s| s.position(review.id))
                    .is_none())
        {
            self.notice = Some((
                "The record changed. Review the current values again.".into(),
                true,
            ));
            return;
        }
        match show(&review) {
            None => self.employee_review = Some(review),
            Some(false) => {}
            Some(true) => {
                let draft = draft.clone();
                let contacts = contacts.normalized().expect("validated by comparison");
                self.contacts_form = Some(contacts.clone());
                let mut role = self.account_form.take();
                self.submit_employee(ctx, &draft, contacts, &mut role);
                self.account_form = role;
                if review.advance
                    && self.busy
                    && self.close_on_success
                    && let Some(s) = self.completeness.as_mut()
                {
                    s.submitted(review.id);
                }
            }
        }
    }

    pub(super) fn submit_employee(
        &mut self,
        ctx: &egui::Context,
        draft: &EmployeeDraft,
        normalized: EmployeeContacts,
        access: &mut Option<AccountDraft>,
    ) {
        if self.busy {
            return;
        }
        if let Some(mut role) = access.take() {
            role.employee_name = draft.full_name.trim().into();
            role.employee_id = draft.id;
            if let Err(error) = role.validate(&self.data) {
                self.notice = Some((error.to_string(), true));
                *access = Some(role);
                return;
            }
            *access = Some(public_access_draft(&role));
            clear_edit_history(
                ctx,
                &["account-initial-password", "account-initial-confirm"],
            );
            self.send(Command::Admin(AdminAction::SaveStaff(
                role,
                draft.clone(),
                normalized,
            )));
        } else {
            self.send(Command::Change(Action::SaveEmployeeRecord(
                draft.clone(),
                normalized,
            )));
        }
        self.close_on_success = self.busy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original(data: &Snapshot) -> (EmployeeDraft, EmployeeContacts) {
        let contacts = data.contacts[0].clone();
        let draft = EmployeeDraft::from(
            data.employees
                .iter()
                .find(|e| e.id == contacts.employee_id)
                .unwrap(),
        );
        (draft, contacts)
    }

    #[test]
    fn preview_uses_effective_values_and_only_changed_fields() {
        let data = DemoStore::new().data;
        let (mut d, mut c) = original(&data);
        d.employee_code = d.employee_code.to_lowercase();
        d.full_name = format!(" {}  ", d.full_name);
        assert!(compare(&data, &d, &c, None, false).is_err());
        d.department = "  Field operations  ".into();
        c.address = "  ".into();
        c.emergency_name = "  Other name  ".into();
        let r = compare(&data, &d, &c, None, false).unwrap();
        assert_eq!(
            r.changes.iter().map(|c| c.field).collect::<Vec<_>>(),
            ["Department", "Address", "Emergency contact"]
        );
        assert_eq!(r.changes[0].after, "Field operations");
        assert!(!r.changes[1].before.is_empty());
        assert_eq!(r.changes[1].after, "");
        assert_eq!(r.changes[2].after, "Other name");
        assert_ne!(data.contacts[0].emergency_name, "Other name");
        c.personal_email = "broken".into();
        assert!(compare(&data, &d, &c, None, false).is_err());
    }

    #[test]
    fn review_requires_personnel_and_matching_owner_without_exposing_credentials() {
        let mut data = DemoStore::new().data;
        let (mut d, mut c) = original(&data);
        d.job_title = "Team lead".into();
        let mut role = AccountDraft::new();
        data.accounts.clear();
        role.email = "fictional@example.invalid".into();
        role.password = "not-a-preview-field".into();
        let r = compare(&data, &d, &c, Some(&role), false).unwrap();
        assert!(
            r.changes
                .iter()
                .all(|change| change.after != role.password && change.before != role.password)
        );
        assert!(compare(&data, &d, &c, Some(&role), true).is_err());
        c.employee_id = Uuid::new_v4();
        assert!(compare(&data, &d, &c, None, false).is_err());
        c.employee_id = d.id.unwrap();
        data.access.role = Role::Manager;
        assert!(compare(&data, &d, &c, None, false).is_err());
    }

    #[test]
    fn review_dismissal_and_changed_snapshot_keep_edits_local() {
        let ctx = egui::Context::default();
        let mut app = HrisApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        assert!(app.data.mode == Mode::Demo);
        app.page = Page::Employees;
        let (mut d, c) = original(&app.data);
        let id = d.id.unwrap();
        app.open_employee(id);
        d.job_title = "Different assignment".into();
        app.employee_form = Some(d.clone());
        app.prepare_review(&d, &c, None, false);
        assert!(app.employee_review.is_some());
        app.review_with(&ctx, |_| Some(false));
        assert!(
            !app.busy && app.employee_review.is_none() && app.employee_form.as_ref() == Some(&d)
        );
        app.prepare_review(&d, &c, None, false);
        app.data
            .employees
            .iter_mut()
            .find(|e| e.id == id)
            .unwrap()
            .job_title = "Changed while reviewing".into();
        app.review_with(&ctx, |_| panic!("stale changes must not be offered"));
        assert!(
            !app.busy && app.employee_review.is_none() && app.employee_form.as_ref() == Some(&d)
        );
    }
}
