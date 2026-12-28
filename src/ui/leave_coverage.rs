//! Advisory coverage from the current protected snapshot. No approval or balance mutations.
use super::*;
use crate::leave::{self, DayPart};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Period(NaiveDate, bool);

impl Period {
    fn label(self) -> String {
        format!(
            "{} · {}",
            self.0.format("%a, %b %-d"),
            if self.1 { "PM" } else { "AM" }
        )
    }
}

// Use filed charge dates even after a policy change. The shared legacy fallback
// only applies when a historical request has no saved daily charges.
fn periods(request: &LeaveRequest) -> Option<Vec<Period>> {
    if request.starts_on.year() != request.ends_on.year() || request.ends_on < request.starts_on {
        return None;
    }
    let mut result = Vec::new();
    let legacy = request.policy.charged_dates.is_empty();
    for charge in request.charges() {
        if !(request.starts_on..=request.ends_on).contains(&charge.date) {
            return None;
        }
        match (charge.units, request.policy.day_part) {
            (2, DayPart::Full) => {
                result.push(Period(charge.date, false));
                result.push(Period(charge.date, true));
            }
            (1, DayPart::Am | DayPart::Pm) if request.starts_on == request.ends_on => {
                result.push(Period(charge.date, request.policy.day_part == DayPart::Pm));
            }
            (2, DayPart::Am | DayPart::Pm) if legacy && request.starts_on == request.ends_on => {
                result.push(Period(charge.date, request.policy.day_part == DayPart::Pm));
            }
            _ => return None,
        }
    }
    result.sort_unstable();
    result.dedup();
    (!result.is_empty()).then_some(result)
}

#[derive(Default)]
struct Counts {
    approved: Vec<usize>,
    pending: Vec<usize>,
    scheduled: usize,
    unknown: usize,
    off: usize,
}

impl Counts {
    fn priority(
        &self,
    ) -> (
        bool,
        usize,
        std::cmp::Reverse<usize>,
        std::cmp::Reverse<usize>,
    ) {
        (
            self.approved.is_empty() && self.pending.is_empty(),
            self.scheduled,
            std::cmp::Reverse(self.approved.len()),
            std::cmp::Reverse(self.pending.len()),
        )
    }
}

struct Coverage<'a> {
    group: String,
    peers: Vec<&'a Employee>,
    rows: BTreeMap<Period, Counts>,
    legacy: bool,
}

fn coverage<'a>(data: &'a Snapshot, request: &LeaveRequest) -> Result<Coverage<'a>, &'static str> {
    const HIDDEN: &str = "Team coverage is unavailable for this request in your current scope.";
    const INCOMPLETE: &str =
        "Charge dates are incomplete. Check the team schedule before deciding.";
    let access = &data.access;
    if request.company_id != data.company.id
        || access.company_id != data.company.id
        || !access.uses_desktop()
        || !leave::can_review(data, request)
    {
        return Err(HIDDEN);
    }
    // A delegated task or broader directory role does not grant team access.
    let visible =
        |e: &&Employee| access.can_read_operational_employee(e) && access.can_review(e.id);
    let person = data
        .active()
        .filter(visible)
        .find(|e| e.id == request.employee_id)
        .ok_or(HIDDEN)?;
    let department = person.department.trim();
    let group = if person.reports_to.is_some() {
        "Same manager".to_owned()
    } else if !department.is_empty() {
        format!("Department · {department}")
    } else {
        return Err("No manager or department is assigned. Check coverage with the team.");
    };
    let mut peers: Vec<_> = data
        .active()
        .filter(|e| e.id != person.id && access.can_read_operational_employee(e))
        .filter(|e| {
            if person.reports_to.is_some() {
                e.reports_to == person.reports_to
            } else {
                e.department.trim().eq_ignore_ascii_case(department)
            }
        })
        .filter(|e| e.joined_on.is_none_or(|start| start <= request.ends_on))
        .collect();
    peers.sort_by_key(|e| (&e.full_name, &e.employee_code, e.id));
    if peers.is_empty() {
        return Err("No other active teammates are visible. Confirm coverage with the team.");
    }
    let mut rows: BTreeMap<_, _> = periods(request)
        .ok_or(INCOMPLETE)?
        .into_iter()
        .map(|period| (period, Counts::default()))
        .collect();
    let indices: HashMap<_, _> = peers.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    let mut conflicts = HashMap::new();
    let mut legacy = request.policy.charged_dates.is_empty();
    for other in &data.leave {
        if other.id == request.id
            || !other.live()
            || other.company_id != request.company_id
            || other.ends_on < request.starts_on
            || other.starts_on > request.ends_on
        {
            continue;
        }
        let Some(&i) = indices.get(&other.employee_id) else {
            continue;
        };
        for period in periods(other).ok_or(INCOMPLETE)? {
            if rows.contains_key(&period) {
                legacy |= other.policy.charged_dates.is_empty();
                // Count a person once per half-day, with confirmed leave first.
                let confirmed = conflicts.entry((period, i)).or_insert(false);
                *confirmed |= other.status == LeaveStatus::Approved;
            }
        }
    }
    // Resolve effective assignments once in date order, including unassignments.
    let mut assignments: Vec<_> = data
        .shifts
        .assignments
        .iter()
        .filter(|a| a.company_id == data.company.id && indices.contains_key(&a.employee_id))
        .collect();
    assignments.sort_by_key(|a| (a.effective_on, a.sequence));
    let mut assignments = assignments.into_iter().peekable();
    let mut plans = vec![None; peers.len()];
    for (&period, counts) in &mut rows {
        while let Some(a) = assignments.next_if(|a| a.effective_on <= period.0) {
            plans[indices[&a.employee_id]] = a.plan.as_ref();
        }
        for (i, e) in peers.iter().enumerate() {
            if e.joined_on.is_some_and(|start| start > period.0) {
                continue;
            }
            match conflicts.get(&(period, i)) {
                Some(true) => counts.approved.push(i),
                Some(false) => counts.pending.push(i),
                None => match plans[i] {
                    None => counts.unknown += 1,
                    Some(plan) if plan.working(data, period.0) => counts.scheduled += 1,
                    Some(_) => counts.off += 1,
                },
            }
        }
    }
    Ok(Coverage {
        group,
        peers,
        rows,
        legacy,
    })
}

fn names(ui: &mut Ui, title: &str, ids: &[usize], peers: &[&Employee], color: Color32) {
    if ids.is_empty() {
        return;
    }
    let summary = ids
        .iter()
        .take(3)
        .map(|i| peers[*i].full_name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let more = if ids.len() > 3 {
        format!(" +{}", ids.len() - 3)
    } else {
        String::new()
    };
    let text = RichText::new(format!("{title} ({}) · {summary}{more}", ids.len())).color(color);
    if ids.len() > 3 {
        egui::CollapsingHeader::new(text)
            .id_salt(title)
            .show(ui, |ui| {
                for &i in ids {
                    ui.label(format!(
                        "{} · {}",
                        peers[i].full_name, peers[i].employee_code
                    ));
                }
            });
    } else {
        ui.label(text);
    }
}

fn details(ui: &mut Ui, period: Period, c: &Counts, peers: &[&Employee]) {
    let p = design::palette(ui);
    ui.push_id(period, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(period.label());
            ui.label(format!("{} scheduled without leave", c.scheduled));
            if c.unknown > 0 {
                ui.label(format!("{} without shift data", c.unknown));
            }
            if c.off > 0 {
                ui.label(format!("{} off shift", c.off));
            }
        });
        names(ui, "Approved", &c.approved, peers, p.text);
        names(ui, "Pending", &c.pending, peers, p.warning);
    });
}

pub(super) fn show(ui: &mut Ui, data: &Snapshot, request: &LeaveRequest) {
    let p = design::palette(ui);
    ui.add_space(8.0);
    #[cfg(feature = "qa-screenshot")]
    if data.mode == Mode::Demo && std::env::var("HRIS_PREVIEW_SCROLL").as_deref() == Ok("coverage")
    {
        ui.scroll_to_cursor(Some(Align::TOP));
    }
    Frame::new()
        .fill(p.selected)
        .corner_radius(10)
        .inner_margin(12)
        .show(ui, |ui| panel(ui, data, request));
    ui.add_space(8.0);
}

fn panel(ui: &mut Ui, data: &Snapshot, request: &LeaveRequest) {
    let p = design::palette(ui);
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 5.0;
    let report = match coverage(data, request) {
        Ok(report) => report,
        Err(message) => {
            ui.strong("Team coverage");
            ui.label(message);
            return;
        }
    };
    let overlaps = report
        .rows
        .values()
        .filter(|r| !r.approved.is_empty() || !r.pending.is_empty())
        .count();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Team coverage").strong().color(p.text));
        ui.label(RichText::new(&report.group).color(p.secondary));
        let (label, color) = match overlaps {
            0 => ("No visible leave overlap".into(), p.accent),
            1 => ("1 overlapping half-day".into(), p.warning),
            n => (format!("{n} overlapping half-days"), p.warning),
        };
        ui.label(RichText::new(label).strong().color(color));
    });
    let Some((&focus, counts)) = report.rows.iter().min_by_key(|(_, c)| c.priority()) else {
        return;
    };
    details(ui, focus, counts, &report.peers);
    if report.rows.len() > 1 {
        let header =
            egui::CollapsingHeader::new(format!("Review all {} half-days", report.rows.len()))
                .id_salt(("coverage", request.id, request.policy.revision));
        #[cfg(feature = "qa-screenshot")]
        let header = header.default_open(
            data.mode == Mode::Demo
                && std::env::var("HRIS_PREVIEW_FORM").as_deref() == Ok("leave-coverage-expanded"),
        );
        header.show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("coverage-days", request.id))
                .max_height(220.0)
                .min_scrolled_height(220.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (&period, c) in &report.rows {
                        ui.separator();
                        details(ui, period, c, &report.peers);
                    }
                });
        });
    }
    let note = "Visible teammates only. Shifts are counted by work date. Confirm hours and handover before approving.";
    ui.label(RichText::new(note).small().color(p.secondary));
    if report.legacy {
        ui.label(
            RichText::new("Earlier records use estimated weekday charges.")
                .small()
                .color(p.secondary),
        );
    }
}

#[cfg(any(test, feature = "qa-screenshot"))]
fn example_assignment(
    employee_id: Uuid,
    company_id: Uuid,
    date: NaiveDate,
) -> crate::shifts::ShiftAssignment {
    crate::shifts::ShiftAssignment {
        id: Uuid::new_v4(),
        company_id,
        employee_id,
        effective_on: date,
        sequence: 1,
        plan: Some(crate::shifts::ShiftPlan {
            template_id: Uuid::new_v4(),
            template_revision: 0,
            name: "Day shift".into(),
            days: vec![1, 2, 3, 4, 5],
            start_minute: 480,
            end_minute: 1020,
            works_on_holidays: false,
            timezone: "Asia/Manila".into(),
            break_rules: vec![],
        }),
        reason: String::new(),
        actor_id: Uuid::nil(),
        actor_name: String::new(),
        created_at: chrono::Utc::now(),
    }
}

#[cfg(feature = "qa-screenshot")]
pub(super) fn preview(data: &mut Snapshot, form: &str) -> Option<Uuid> {
    let demo = DemoStore::new().data;
    let manager = Uuid::from_u128(103);
    let day = (0..14)
        .map(|i| data.company.today() + Duration::days(i))
        .find(|d| {
            d.weekday() == chrono::Weekday::Tue
                && d.day() < 30
                && data.leave_setup.policy.working(*d)
        })?;
    data.employees = demo.employees;
    data.shifts.assignments.clear();
    data.leave_setup.policy.types[0].approval_chain = vec![leave::ApprovalRule::default()];
    let mut target = None;
    for n in [101, 102, 104, 105, 106] {
        let id = Uuid::from_u128(n);
        let person = data.employees.iter_mut().find(|e| e.id == id)?;
        person.reports_to = Some(manager);
        if data.access.role == Role::Manager && !data.access.direct_reports.contains(&id) {
            data.access.direct_reports.push(id);
        }
        if n != 106 {
            data.shifts
                .assignments
                .push(example_assignment(id, data.company.id, day));
        }
        if n > 104 || (n != 101 && form == "leave-coverage-clear") {
            continue;
        }
        let draft = LeaveDraft {
            employee_id: Some(id),
            starts_on: day.to_string(),
            ends_on: if n == 101 {
                (day + Duration::days(1)).to_string()
            } else {
                day.to_string()
            },
            reason: if n == 101 {
                "Family trip".into()
            } else {
                String::new()
            },
            options: leave::LeaveOptions {
                type_code: "annual".into(),
                day_part: if n == 101 { DayPart::Full } else { DayPart::Am },
            },
            ..Default::default()
        };
        let mut row = leave::prepare(data, &draft).ok()?;
        if n == 101 {
            target = Some(row.id);
        }
        if n == 102 {
            row.status = LeaveStatus::Approved;
        }
        data.leave.push(row);
    }
    if data.access.role == Role::Manager {
        data.employees
            .retain(|e| data.access.can_read_operational_employee(e));
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        approvals,
        leave::{ApprovalStep, ApproverKind, DayCharge},
    };

    fn setup() -> (Snapshot, LeaveRequest) {
        let mut data = DemoStore::new().data;
        let mut row = data.leave[0].clone();
        data.leave.clear();
        data.shifts.assignments.clear();
        row.starts_on = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        row.ends_on = row.starts_on;
        row.policy.charged_dates = vec![DayCharge {
            date: row.starts_on,
            units: 2,
        }];
        row.policy.charged_units = 2;
        for e in &mut data.employees {
            e.joined_on = None;
            e.reports_to = matches!(e.id.as_u128(), 101 | 102 | 104 | 105 | 107)
                .then_some(Uuid::from_u128(103));
        }
        (data, row)
    }
    fn peer(row: &LeaveRequest, id: u128, part: DayPart, status: LeaveStatus) -> LeaveRequest {
        let mut other = row.clone();
        other.id = Uuid::new_v4();
        other.employee_id = Uuid::from_u128(id);
        other.policy.day_part = part;
        other.policy.charged_dates[0].units = if part == DayPart::Full { 2 } else { 1 };
        other.policy.charged_units = other.policy.charged_dates[0].units;
        other.status = status;
        other
    }
    #[test]
    fn filed_dates_and_halves_control_overlaps_even_after_a_policy_change() {
        let (mut data, mut row) = setup();
        row.ends_on = row.starts_on + Duration::days(2);
        row.policy.charged_dates.push(DayCharge {
            date: row.ends_on,
            units: 2,
        });
        row.policy.charged_units = 4;
        data.leave_setup.policy.workweek.clear();
        let mut gap = peer(&row, 104, DayPart::Full, LeaveStatus::Approved);
        gap.policy.charged_dates = vec![DayCharge {
            date: row.starts_on + Duration::days(1),
            units: 2,
        }];
        let mut am = peer(&row, 102, DayPart::Am, LeaveStatus::Pending);
        am.ends_on = am.starts_on;
        am.policy.charged_dates.truncate(1);
        data.leave = vec![gap, am];
        let r = coverage(&data, &row).unwrap();
        assert_eq!(r.rows.len(), 4);
        assert_eq!(r.rows[&Period(row.starts_on, false)].pending.len(), 1);
        assert!(r.rows[&Period(row.starts_on, true)].pending.is_empty());
        assert!(r.rows.values().all(|c| c.approved.is_empty()));
    }
    #[test]
    fn one_person_once_and_only_live_in_scope_requests() {
        let (mut data, row) = setup();
        let mut foreign = peer(&row, 104, DayPart::Full, LeaveStatus::Approved);
        foreign.company_id = Uuid::nil();
        data.leave = vec![foreign];
        for (id, status) in [
            (102, LeaveStatus::Pending),
            (102, LeaveStatus::Approved),
            (104, LeaveStatus::Rejected),
            (105, LeaveStatus::Cancelled),
            (101, LeaveStatus::Approved),
            (107, LeaveStatus::Approved),
            (106, LeaveStatus::Pending),
        ] {
            data.leave.push(peer(&row, id, DayPart::Full, status));
        }
        let r = coverage(&data, &row).unwrap();
        for c in r.rows.values() {
            assert_eq!((c.approved.len(), c.pending.len(), c.unknown), (1, 0, 2));
            assert_eq!(r.peers[c.approved[0]].id, Uuid::from_u128(102));
        }
    }
    #[test]
    fn shifts_apply_effective_dates_holiday_rules_and_unassignments() {
        let (mut data, row) = setup();
        let day = row.starts_on;
        let assignment = |n| example_assignment(Uuid::from_u128(n), row.company_id, day);
        let mut working = assignment(102);
        working.plan.as_mut().unwrap().works_on_holidays = true;
        let mut ended = assignment(105);
        ended.sequence = 2;
        ended.plan = None;
        let mut future = assignment(104);
        future.effective_on = day.succ_opt().unwrap();
        future.plan = None;
        data.shifts.assignments = vec![ended, assignment(105), future, assignment(104), working];
        data.leave_setup.policy.holidays = vec![leave::Holiday {
            date: day,
            name: "Closure".into(),
        }];
        let r = coverage(&data, &row).unwrap();
        let c = &r.rows[&Period(day, false)];
        assert_eq!((c.scheduled, c.unknown, c.off), (1, 1, 1));
    }
    #[test]
    fn changed_membership_and_ineligible_decisions_fail_closed() {
        let (mut data, mut row) = setup();
        data.access.role = Role::Manager;
        data.access.employee_id = Some(Uuid::from_u128(103));
        data.access.direct_reports = vec![row.employee_id, Uuid::from_u128(102)];
        let r = coverage(&data, &row).unwrap();
        assert_eq!(r.peers.len(), 1);
        data.employees[2].reports_to = None;
        assert!(coverage(&data, &row).is_err());
        data.employees[2].reports_to = data.access.employee_id;
        data.access.direct_reports.clear();
        row.policy.approval_steps = vec![ApprovalStep {
            employee_id: data.access.employee_id,
            kind: ApproverKind::Person,
            ..Default::default()
        }];
        assert!(leave::can_review(&data, &row));
        assert!(coverage(&data, &row).is_err());
        data.access = crate::access::Access::demo_admin();
        row.policy.approval_steps.clear();
        data.access.employee_id = Some(row.employee_id);
        assert!(coverage(&data, &row).is_err());
        data.access.employee_id = None;
        row.status = LeaveStatus::Approved;
        assert!(coverage(&data, &row).is_err());
    }
    #[test]
    fn foreign_delegation_does_not_reveal_a_team() {
        let (mut data, row) = setup();
        data.access.role = Role::Manager;
        data.access.employee_id = Some(Uuid::from_u128(106));
        data.access.user_id = Uuid::new_v4();
        data.access.direct_reports.clear();
        let mut ctx = approvals::Context::empty(&data);
        let today = data.company.today();
        let id = Uuid::new_v4();
        ctx.grants.push(approvals::Grant {
            id,
            scope: approvals::Scope::Leave,
            principal_id: Uuid::new_v4(),
            delegate_id: data.access.user_id,
            principal_employee_id: Uuid::from_u128(103),
            delegate_employee_id: data.access.employee_id.unwrap(),
            principal_role: Role::Manager,
            delegate_role: Role::Manager,
            principal_staff_roles: None,
            delegate_staff_roles: None,
            principal_name: String::new(),
            delegate_name: String::new(),
            starts_on: today,
            ends_on: today,
            current: true,
            company_revision: 1,
        });
        ctx.permits.push(approvals::Permit {
            scope: approvals::Scope::Leave,
            request_id: row.id,
            request_revision: row.policy.revision,
            delegation_id: id,
            source_current: true,
        });
        data.approvals = Some(ctx);
        assert!(leave::can_review(&data, &row));
        assert!(coverage(&data, &row).is_err());
    }
    #[test]
    fn no_manager_uses_nonempty_department_and_respects_company_and_join_dates() {
        let (mut data, row) = setup();
        data.employees[1].reports_to = None;
        data.employees[4].department = " engineering ".into();
        assert_eq!(coverage(&data, &row).unwrap().peers.len(), 1);
        data.employees[4].joined_on = row.ends_on.succ_opt();
        assert!(coverage(&data, &row).is_err());
        data.employees[4].joined_on = None;
        data.employees[4].company_id = Uuid::nil();
        assert!(coverage(&data, &row).is_err());
        data.employees[1].department.clear();
        assert!(coverage(&data, &row).is_err());
    }
    #[test]
    fn afternoon_requests_exclude_morning_only_leave_and_preserve_legacy_warning() {
        let (mut data, mut row) = setup();
        row = peer(&row, 101, DayPart::Pm, LeaveStatus::Pending);
        data.leave = vec![peer(&row, 102, DayPart::Am, LeaveStatus::Approved)];
        let r = coverage(&data, &row).unwrap();
        assert_eq!(r.rows.len(), 1);
        assert!(r.rows[&Period(row.starts_on, true)].approved.is_empty());
        data.leave[0].policy.charged_dates.clear();
        data.leave[0].policy.day_part = DayPart::Full;
        let r = coverage(&data, &row).unwrap();
        assert!(r.legacy);
        assert_eq!(r.rows[&Period(row.starts_on, true)].approved.len(), 1);
        data.leave[0].policy.charged_dates = vec![DayCharge {
            date: row.starts_on,
            units: 1,
        }];
        assert!(coverage(&data, &row).is_err());
    }
    #[test]
    fn focus_prefers_conflicts_then_fewest_scheduled_peers() {
        let (mut data, row) = setup();
        data.shifts.assignments.push(example_assignment(
            Uuid::from_u128(104),
            data.company.id,
            row.starts_on,
        ));
        data.leave = vec![
            peer(&row, 102, DayPart::Am, LeaveStatus::Pending),
            peer(&row, 104, DayPart::Pm, LeaveStatus::Approved),
        ];
        let r = coverage(&data, &row).unwrap();
        let (period, _) = r.rows.iter().min_by_key(|(_, c)| c.priority()).unwrap();
        assert_eq!(*period, Period(row.starts_on, true));
    }
}
