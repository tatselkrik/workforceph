//! Read-only summaries rebuilt from the current protected snapshot.
use super::*;
use crate::staff_roles::Capability;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

const PAGE: usize = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Area {
    Employment,
    Documents,
    Leave,
    Attendance,
    Shifts,
}
impl Area {
    fn label(self) -> &'static str {
        match self {
            Self::Employment => "Employment",
            Self::Documents => "Documents",
            Self::Leave => "Leave",
            Self::Attendance => "Attendance",
            Self::Shifts => "Shifts",
        }
    }
}

#[derive(Debug)]
struct Entry<'a> {
    area: Area,
    at: DateTime<Utc>,
    sequence: i64,
    id: Uuid,
    title: String,
    detail: String,
    actor: &'a str,
}

fn date(day: NaiveDate) -> String {
    day.format("%b %-d, %Y").to_string()
}

fn entries(data: &Snapshot, employee: Uuid) -> Vec<Entry<'_>> {
    let company = data.company.id;
    let own = |c, e| c == company && e == employee;
    if data.access.company_id != company
        || !data.access.allows(Capability::Personnel)
        || !data.employees.iter().any(|e| own(e.company_id, e.id))
    {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let state_matches =
        |s: &crate::history::EmploymentState| own(s.employee.company_id, s.employee.id);
    for e in crate::history::timeline(data, employee) {
        if !state_matches(&e.after_record) || !e.before_record.as_ref().is_none_or(state_matches) {
            continue;
        }
        let detail = match e.kind {
            crate::history::HistoryKind::Updated => e
                .changes()
                .iter()
                .map(|c| c.label)
                .collect::<Vec<_>>()
                .join(", "),
            crate::history::HistoryKind::StartingSnapshot => {
                "First saved snapshot. Earlier changes are unavailable.".into()
            }
            crate::history::HistoryKind::Created => "Employee record added".into(),
        };
        rows.push(Entry {
            area: Area::Employment,
            at: e.recorded_at,
            sequence: e.sequence,
            id: e.id,
            title: e.kind.label().into(),
            detail,
            actor: &e.actor_name,
        });
    }
    if documents::authorize(data, employee).is_ok() {
        for e in &data.document_events {
            let matches = |d: &documents::EmployeeDocument| {
                d.id == e.document_id && own(d.company_id, d.employee_id)
            };
            if !own(e.company_id, e.employee_id)
                || !matches(&e.after_record)
                || !e.before_record.as_ref().is_none_or(matches)
            {
                continue;
            }
            let action = match e.kind.as_str() {
                "uploaded" => "Document uploaded",
                "details_updated" => "Document details updated",
                "archived" => "Document archived",
                "restored" => "Document restored",
                _ => continue,
            };
            rows.push(Entry {
                area: Area::Documents,
                at: e.recorded_at,
                sequence: e.sequence,
                id: e.id,
                title: action.into(),
                detail: e.after_record.details.category.label().into(),
                actor: &e.actor_name,
            });
        }
    }
    if data.access.allows(Capability::LeaveAdministration) {
        let requests: HashMap<_, _> = data
            .leave
            .iter()
            .filter(|r| own(r.company_id, r.employee_id))
            .map(|r| (r.id, r))
            .collect();
        for e in &data.leave_setup.events {
            if !own(e.company_id, e.employee_id) {
                continue;
            }
            let Some(r) = requests.get(&e.request_id) else {
                continue;
            };
            let action = match e.action.as_str() {
                "submitted" => "Leave submitted",
                "approved_step" => "Leave step approved",
                "cancelled" => "Leave cancelled",
                "rejected" => "Leave rejected",
                _ => continue,
            };
            let detail = if r.starts_on == r.ends_on {
                let part = match r.policy.day_part {
                    crate::leave::DayPart::Full => "Full day",
                    other => other.label(),
                };
                format!("{} · {part}", date(r.starts_on))
            } else {
                format!("{} – {}", date(r.starts_on), date(r.ends_on))
            };
            rows.push(Entry {
                area: Area::Leave,
                at: e.created_at,
                sequence: e.revision,
                id: e.id,
                title: action.into(),
                detail,
                actor: &e.actor_name,
            });
        }
    }
    if data.access.allows(Capability::AttendanceAdministration) {
        for e in data
            .shifts
            .assignments
            .iter()
            .filter(|e| own(e.company_id, e.employee_id))
        {
            rows.push(Entry {
                area: Area::Shifts,
                at: e.created_at,
                sequence: e.sequence,
                id: e.id,
                title: if e.plan.is_some() {
                    "Shift assigned"
                } else {
                    "Shift removed"
                }
                .into(),
                detail: format!("Effective {}", date(e.effective_on)),
                actor: &e.actor_name,
            });
        }
        for e in &data.corrections {
            let matches = |a: &Attendance| {
                own(a.company_id, a.employee_id)
                    && a.id == e.attendance_id
                    && a.work_date == e.work_date
            };
            if !own(e.company_id, e.employee_id)
                || !matches(&e.after_record)
                || !e.before_record.as_ref().is_none_or(matches)
            {
                continue;
            }
            rows.push(Entry {
                area: Area::Attendance,
                at: e.created_at,
                sequence: e.after_record.revision,
                id: e.id,
                title: if e.before_record.is_some() {
                    "Attendance corrected"
                } else {
                    "Attendance added"
                }
                .into(),
                detail: format!("Work date {}", date(e.work_date)),
                actor: &e.actor_name,
            });
        }
        let corrections: HashMap<_, _> = data
            .requests
            .records
            .iter()
            .filter(|r| own(r.company_id, r.employee_id))
            .map(|r| (r.id, r.work_date))
            .collect();
        let overtime: HashMap<_, _> = data
            .overtime
            .records
            .iter()
            .filter(|r| own(r.company_id, r.employee_id))
            .map(|r| (r.id, r.work_date))
            .collect();
        for e in data
            .requests
            .events
            .iter()
            .filter(|e| own(e.company_id, e.employee_id))
        {
            if let Some(day) = corrections.get(&e.request_id) {
                rows.push(Entry {
                    area: Area::Attendance,
                    at: e.created_at,
                    sequence: 0,
                    id: e.id,
                    title: format!("Correction request · {}", e.status.label()),
                    detail: format!("Work date {}", date(*day)),
                    actor: &e.actor_name,
                });
            }
        }
        for e in data
            .overtime
            .events
            .iter()
            .filter(|e| own(e.company_id, e.employee_id))
        {
            if let Some(day) = overtime.get(&e.request_id) {
                rows.push(Entry {
                    area: Area::Attendance,
                    at: e.created_at,
                    sequence: 0,
                    id: e.id,
                    title: format!("Overtime · {}", e.status.label()),
                    detail: format!("Work date {}", date(*day)),
                    actor: &e.actor_name,
                });
            }
        }
    }
    rows.sort_unstable_by_key(|e| std::cmp::Reverse((e.at, e.area, e.sequence, e.id)));
    rows
}

#[derive(Default)]
pub(super) struct State {
    area: Option<Area>,
    days: Option<i64>,
    extra: usize,
}

impl State {
    fn matches(&self, area: Area, day: NaiveDate, today: NaiveDate) -> bool {
        self.area.is_none_or(|a| area == a)
            && self
                .days
                .is_none_or(|d| (0..d).contains(&(today - day).num_days()))
    }

    pub(super) fn show(&mut self, ui: &mut Ui, data: &Snapshot, id: Uuid, format: &str) {
        let p = design::palette(ui);
        let zone = data.company.tz();
        let today = data.company.today();
        let previous = (self.area, self.days);
        let compact = ui.available_height() < 300. || ui.available_width() < 640.;
        let categories = |ui: &mut Ui| {
            ui.selectable_value(
                &mut self.area,
                None,
                if compact { "All categories" } else { "All" },
            );
            for area in [
                Area::Employment,
                Area::Documents,
                Area::Leave,
                Area::Attendance,
                Area::Shifts,
            ] {
                ui.selectable_value(&mut self.area, Some(area), area.label());
            }
        };
        let mut periods = |ui: &mut Ui| {
            for (days, label) in [
                (None, "All time"),
                (Some(30), "Last 30 days"),
                (Some(90), "Last 90 days"),
            ] {
                ui.selectable_value(&mut self.days, days, label);
            }
        };
        let clear = |ui: &mut Ui| {
            (previous.0.is_some() || previous.1.is_some()) && ui.link("Clear filters").clicked()
        };
        let reset = if compact {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("activity_area")
                    .selected_text(previous.0.map_or("All categories", Area::label))
                    .show_ui(ui, categories);
                egui::ComboBox::from_id_salt("activity_period")
                    .selected_text(
                        previous
                            .1
                            .map_or_else(|| "All time".to_string(), |d| format!("Last {d} days")),
                    )
                    .show_ui(ui, periods);
                clear(ui)
            })
            .inner
        } else {
            ui.horizontal_wrapped(categories);
            ui.horizontal_wrapped(|ui| {
                periods(ui);
                clear(ui)
            })
            .inner
        };
        if reset {
            *self = Self::default();
        }
        if previous != (self.area, self.days) {
            self.extra = 0;
        }
        let mut rows = entries(data, id);
        let empty = rows.is_empty();
        rows.retain(|r| self.matches(r.area, r.at.with_timezone(&zone).date_naive(), today));
        if rows.is_empty() {
            ui.label(if empty {
                "No recorded activity for this employee."
            } else {
                "No activity matches these filters."
            });
            return;
        }
        let limit = (PAGE + self.extra).min(rows.len());
        ui.small(format!(
            "Showing {limit} of {} saved events · Newest first · {zone}",
            rows.len()
        ));
        let mut last = None;
        for row in &rows[..limit] {
            let local = row.at.with_timezone(&zone);
            let day = local.date_naive();
            if last != Some(day) {
                ui.add_space(5.);
                ui.label(
                    RichText::new(local.format("%A, %B %-d, %Y").to_string())
                        .font(design::semibold(15.)),
                );
                last = Some(day);
            }
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(90., 18.),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(90.);
                        ui.label(
                            RichText::new(local.format(format).to_string()).color(p.secondary),
                        );
                        ui.label(RichText::new(row.area.label()).color(p.accent).small());
                    },
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().interact_size.y = 18.0;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&row.title).font(design::semibold(15.)));
                        if !row.actor.trim().is_empty() {
                            ui.label(RichText::new(format!("by {}", row.actor)).color(p.secondary));
                        }
                    });
                    if !row.detail.is_empty() {
                        ui.label(RichText::new(&row.detail).color(p.secondary));
                    }
                });
            });
        }
        if limit < rows.len()
            && ui
                .button(format!("Show {} more", (rows.len() - limit).min(PAGE)))
                .clicked()
        {
            self.extra += PAGE;
        }
    }
}

#[cfg(any(test, feature = "qa-screenshot"))]
fn example(data: &mut Snapshot) -> Uuid {
    let id = Uuid::from_u128(101);
    let at = data
        .company
        .today()
        .pred_opt()
        .unwrap()
        .and_hms_opt(14, 25, 0)
        .unwrap()
        .and_local_timezone(data.company.tz())
        .earliest()
        .unwrap()
        .to_utc();
    let event = data
        .employment_history
        .iter_mut()
        .find(|e| e.employee_id == id)
        .unwrap();
    event.recorded_at = at - Duration::days(100);
    let mut updated = event.clone();
    updated.id = Uuid::new_v4();
    updated.sequence += 100;
    updated.kind = crate::history::HistoryKind::Updated;
    let mut old = updated.after_record.clone();
    old.employee.job_title = "Assistant".into();
    updated.before_record = Some(old);
    updated.recorded_at = at - Duration::hours(4);
    updated.actor_name = "Alex Rivera".into();
    data.employment_history.push(updated);
    let req = data.leave.iter().find(|r| r.employee_id == id).unwrap().id;
    crate::leave::demo_event(data, req, "submitted", "Private note");
    let e = data.leave_setup.events.last_mut().unwrap();
    e.created_at = at;
    e.actor_name = "Jamie Santos".into();
    data.shifts
        .assignments
        .push(crate::shifts::ShiftAssignment {
            id: Uuid::new_v4(),
            employee_id: id,
            company_id: data.company.id,
            effective_on: data.company.today(),
            sequence: 1,
            plan: None,
            reason: "Private reason".into(),
            actor_id: data.access.user_id,
            actor_name: "Alex Rivera".into(),
            created_at: at - Duration::days(2),
        });
    id
}

#[cfg(feature = "qa-screenshot")]
pub(super) fn preview(app: &mut HrisApp) {
    let id = example(&mut app.data);
    app.open_employee(id);
    app.contacts_section = ContactSection::Activity;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn document_summaries_omit_contents_and_ignore_cross_record_snapshots() {
        let mut data = DemoStore::new().data;
        let id = example(&mut data);
        let now = Utc::now();
        let doc = documents::EmployeeDocument {
            id: Uuid::new_v4(),
            company_id: data.company.id,
            employee_id: id,
            details: documents::DocumentDetails {
                category: DocumentCategory::Contract,
                title: "Private title".into(),
                notes: "Private notes".into(),
                issued_on: None,
                expires_on: None,
                contract_start: None,
                contract_end: None,
            },
            original_filename: "Private.pdf".into(),
            mime_type: "application/pdf".into(),
            byte_size: 10,
            sha256: String::new(),
            object_name: "Private path".into(),
            state: DocumentState::Ready,
            archived: false,
            revision: 1,
            created_by: data.access.user_id,
            created_by_name: "Sample".into(),
            created_at: now,
            updated_at: now,
        };
        data.document_events.push(documents::DocumentEvent {
            id: Uuid::new_v4(),
            company_id: data.company.id,
            employee_id: id,
            document_id: doc.id,
            sequence: 1,
            kind: "uploaded".into(),
            actor_id: data.access.user_id,
            actor_name: "Sample".into(),
            actor_role: Role::Administrator,
            before_record: None,
            after_record: doc,
            recorded_at: now,
        });
        let rows = entries(&data, id);
        assert_eq!(rows[0].area, Area::Documents);
        assert_eq!(rows[0].detail, DocumentCategory::Contract.label());
        assert!(!format!("{rows:?}").contains("Private"));
        data.document_events[0].after_record.employee_id = Uuid::nil();
        assert!(entries(&data, id).iter().all(|r| r.area != Area::Documents));
    }

    #[test]
    fn correction_and_review_entries_keep_distinct_event_times_and_work_dates() {
        let mut data = DemoStore::new().data;
        let id = example(&mut data);
        let mut a = data
            .attendance
            .iter()
            .find(|a| a.employee_id == id)
            .unwrap()
            .clone();
        let now = Utc::now();
        a.work_date = data.company.today() - Duration::days(5);
        let company_id = data.company.id;
        let actor_id = data.access.user_id;
        data.corrections.push(crate::corrections::CorrectionEvent {
            id: Uuid::new_v4(),
            company_id,
            employee_id: id,
            attendance_id: a.id,
            work_date: a.work_date,
            actor_id,
            actor_name: "Sample".into(),
            actor_role: Role::Administrator,
            reason: "Private reason".into(),
            before_record: Some(a.clone()),
            after_record: a.clone(),
            created_at: now,
        });
        let request_id = Uuid::new_v4();
        data.overtime.records.push(crate::overtime::Request {
            id: request_id,
            company_id,
            employee_id: id,
            attendance_id: a.id,
            employee_name: String::new(),
            employee_code: String::new(),
            submitted_by: actor_id,
            work_date: a.work_date,
            requested_minutes: 30,
            basis: crate::overtime::Basis {
                attendance: a.clone(),
                breaks: vec![],
                minutes: 30,
            },
            status: crate::overtime::Status::Approved,
            approved_minutes: Some(30),
            reason: "Private".into(),
            revision: 1,
            created_at: now,
        });
        data.overtime.events.push(crate::overtime::Event {
            id: Uuid::new_v4(),
            company_id,
            employee_id: id,
            request_id,
            actor_id,
            actor_name: "Sample".into(),
            actor_role: Role::Administrator,
            status: crate::overtime::Status::Pending,
            reason: "Private".into(),
            before_status: None,
            before_approved_minutes: None,
            approved_minutes: None,
            created_at: now - Duration::minutes(3),
        });
        let rows = entries(&data, id);
        assert_eq!(rows[0].title, "Attendance corrected");
        assert_eq!(rows[0].at, now);
        assert_eq!(rows[1].title, "Overtime · Pending");
        assert_eq!(rows[1].detail, format!("Work date {}", date(a.work_date)));
        assert!(!format!("{rows:?}").contains("Private"));
        data.overtime.records[0].company_id = Uuid::nil();
        data.corrections[0].after_record.id = Uuid::nil();
        assert!(
            entries(&data, id)
                .iter()
                .all(|r| r.area != Area::Attendance)
        );
    }

    #[test]
    fn timeline_follows_current_permissions_even_for_archived_people() {
        let mut data = DemoStore::new().data;
        let id = example(&mut data);
        data.employees
            .iter_mut()
            .find(|e| e.id == id)
            .unwrap()
            .status = EmployeeStatus::Archived;
        for role in [Role::Administrator, Role::HrGeneralist] {
            data.access.role = role;
            assert_eq!(entries(&data, id).len(), 4);
        }
        data.access.direct_reports.push(id);
        data.access.employee_id = Some(id);
        for role in [Role::Manager, Role::Employee] {
            data.access.role = role;
            assert!(entries(&data, id).is_empty());
        }
        data.access.role = Role::Administrator;
        data.access.company_id = Uuid::new_v4();
        assert!(entries(&data, id).is_empty());
    }

    #[test]
    fn mismatched_parents_snapshots_and_other_people_stay_out() {
        let mut data = DemoStore::new().data;
        let id = example(&mut data);
        data.employment_history
            .last_mut()
            .unwrap()
            .before_record
            .as_mut()
            .unwrap()
            .employee
            .id = Uuid::nil();
        data.shifts.assignments.last_mut().unwrap().company_id = Uuid::nil();
        data.leave
            .iter_mut()
            .find(|r| r.employee_id == id)
            .unwrap()
            .employee_id = Uuid::nil();
        assert_eq!(entries(&data, id).len(), 1);
        data.employees.retain(|e| e.id != id);
        assert!(entries(&data, id).is_empty());
    }

    #[test]
    fn orders_saved_actions_without_reasons_or_current_status_substitution() {
        let mut data = DemoStore::new().data;
        let id = example(&mut data);
        let mut step = data.leave_setup.events.last().unwrap().clone();
        step.id = Uuid::new_v4();
        step.action = "approved_step".into();
        step.revision += 1;
        data.leave_setup.events.push(step);
        data.leave_setup.events.reverse();
        let rows = entries(&data, id);
        assert_eq!(rows[0].title, "Leave step approved");
        assert_eq!(rows[1].title, "Leave submitted");
        assert_eq!(rows[2].detail, "Job title");
        assert_eq!(rows[3].area, Area::Shifts);
        assert!(rows.windows(2).all(|w| w[0].at >= w[1].at));
        assert!(!format!("{rows:?}").contains("Private"));
    }

    #[test]
    fn windows_are_inclusive_company_days_and_intersect_the_category() {
        let mut data = DemoStore::new().data;
        data.company.timezone = "Asia/Manila".into();
        let stamp = "2026-11-30T16:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let day = stamp.with_timezone(&data.company.tz()).date_naive();
        assert_eq!(day, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        for span in [30, 90] {
            let state = State {
                area: Some(Area::Leave),
                days: Some(span),
                ..Default::default()
            };
            let today = day + Duration::days(span - 1);
            assert!(state.matches(Area::Leave, day, today));
            assert!(state.matches(Area::Leave, today, today));
            assert!(!state.matches(Area::Leave, day - Duration::days(1), today));
            assert!(!state.matches(Area::Leave, today + Duration::days(1), today));
            assert!(!state.matches(Area::Employment, day, today));
        }
    }
}
