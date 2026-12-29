//! Review hints for the already scoped daily roster. No attendance writes.
use super::*;
use crate::{
    attendance::DailyRow,
    calculations::{self, CalculationStatus as Status, WindowStatus},
};
use chrono::{DateTime, Utc};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Issue {
    Missing,
    Unclosed,
    Late,
    Early,
    Review,
}

impl Issue {
    const ALL: [Issue; 5] = [
        Self::Missing,
        Self::Unclosed,
        Self::Late,
        Self::Early,
        Self::Review,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Missing => "Missing check-in",
            Self::Unclosed => "Open past end",
            Self::Late => "Late arrival",
            Self::Early => "Undertime",
            Self::Review => "Review rules",
        }
    }
}

#[derive(Default)]
pub(super) struct Board {
    pub(super) selected: Option<Issue>,
    reasons: HashMap<Uuid, Vec<(Issue, String)>>,
}

fn classify(
    data: &Snapshot,
    row: &DailyRow,
    date: NaiveDate,
    now: DateTime<Utc>,
) -> Vec<(Issue, String)> {
    let past = date < now.with_timezone(&data.company.tz()).date_naive();
    let Some(record) = &row.attendance else {
        if !row.scheduled_workday || row.approved_leave_units >= 2 {
            return vec![];
        }
        // A half-day charge alone does not identify which half should be worked.
        let due = match &row.planned_shift {
            Some(plan) if plan.start_minute < 1440 && plan.end_minute < 1440 => plan
                .boundary(date, row.approved_leave_units > 0)
                .is_ok_and(|t| now >= t),
            None => past,
            _ => false,
        };
        return if due {
            vec![(
                Issue::Missing,
                if row.approved_leave_units > 0 {
                    "No check-in · half-day leave"
                } else {
                    "No check-in recorded"
                }
                .to_owned(),
            )]
        } else {
            vec![]
        };
    };
    let calc = calculations::calculate(data, record);
    let mut reasons = Vec::new();
    if record.checked_out_at.is_none() {
        let deadline = record
            .calculation_snapshot
            .as_ref()
            .filter(|s| {
                s.version == 1
                    && s.policy.company_id == record.company_id
                    && s.window_status == WindowStatus::Ready
            })
            .and_then(|s| s.planned_start.zip(s.planned_end))
            .filter(|(a, b)| b > a)
            .map(|(_, b)| b)
            .or_else(|| {
                record
                    .planned_shift
                    .as_ref()
                    .filter(|p| p.end_minute < 1440)
                    .and_then(|p| p.boundary(date, true).ok())
            });
        if deadline.map_or(past && record.planned_shift.is_none(), |end| now >= end) {
            let message = if data.breaks.open(record.id).is_some() {
                "Still checked in · open break"
            } else if deadline.is_some() {
                "Still checked in after shift"
            } else {
                "Earlier day · still checked in"
            };
            reasons.push((Issue::Unclosed, message.to_owned()));
        }
    }
    if row.approved_leave_units > 0 {
        reasons.push((Issue::Review, "Attendance on approved leave".into()));
        return reasons;
    }
    match calc.status {
        Status::Ready | Status::InProgress | Status::BreakInProgress => {
            if let Some(n) = calc.late_seconds.filter(|n| *n > 0) {
                reasons.push((Issue::Late, format!("Late arrival · {} min", n / 60)));
            }
            if let Some(n) = calc.undertime_seconds.filter(|n| *n > 0) {
                reasons.push((Issue::Early, format!("Undertime · {} min", n / 60)));
            }
        }
        status => reasons.push((Issue::Review, status.label().into())),
    }
    reasons
}

impl Board {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        data: &Snapshot,
        rows: &mut Vec<DailyRow>,
        date: NaiveDate,
    ) -> bool {
        let before = self.selected;
        let now = Utc::now();
        self.reasons.clear();
        let mut counts = [0usize; 5];
        for row in rows.iter() {
            let flags = classify(data, row, date, now);
            for (kind, _) in &flags {
                counts[*kind as usize] += 1;
            }
            if !flags.is_empty() {
                self.reasons.insert(row.employee.id, flags);
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Attendance exceptions");
            ui.small(format!(
                "{} of {} people to review",
                self.reasons.len(),
                rows.len()
            ));
            if self.selected.is_some() && ui.link("Clear exception").clicked() {
                self.selected = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for issue in Issue::ALL {
                let count = counts[issue as usize];
                let active = self.selected == Some(issue);
                let label = format!("{} ({count})", issue.label());
                if ui
                    .add_enabled(count > 0 || active, egui::Button::selectable(active, label))
                    .clicked()
                {
                    self.selected = (!active).then_some(issue);
                }
            }
        });
        ui.small("Select a count to narrow this list. One person can have several flags. A missing punch does not confirm absence.");
        if let Some(issue) = self.selected {
            rows.retain(|row| {
                self.reasons
                    .get(&row.employee.id)
                    .is_some_and(|v| v.iter().any(|(kind, _)| *kind == issue))
            });
        }
        before != self.selected
    }
    pub(super) fn labels(&self, ui: &mut Ui, id: Uuid) {
        if let Some(reasons) = self.reasons.get(&id) {
            for (_, reason) in reasons {
                ui.add(
                    egui::Label::new(
                        RichText::new(reason)
                            .small()
                            .color(ui.visuals().warn_fg_color),
                    )
                    .wrap(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{calculations::CalculationSnapshot, shifts::ShiftPlan};
    use chrono::TimeZone;
    fn sample() -> (Snapshot, DailyRow, NaiveDate, DateTime<Utc>) {
        let mut data = DemoStore::new().data;
        data.leave.clear();
        data.calculations.policy.company_id = data.company.id;
        let date = NaiveDate::from_ymd_opt(2026, 11, 2).unwrap();
        let plan = ShiftPlan {
            template_id: Uuid::new_v4(),
            template_revision: 1,
            name: "Night".into(),
            days: vec![1],
            start_minute: 1320,
            end_minute: 360,
            break_rules: vec![],
            works_on_holidays: true,
            timezone: "Asia/Manila".into(),
        };
        let row = DailyRow {
            employee: data.employees[0].clone(),
            attendance: None,
            approved_leave: None,
            approved_leave_units: 0,
            scheduled_workday: true,
            planned_shift: Some(plan),
        };
        (
            data,
            row,
            date,
            Utc.with_ymd_and_hms(2026, 11, 2, 14, 0, 0).unwrap(),
        )
    }
    #[test]
    fn due_time_respects_leave_nonwork_and_overnight_boundaries() {
        let (d, mut row, date, start) = sample();
        assert!(classify(&d, &row, date, start - Duration::minutes(1)).is_empty());
        assert_eq!(classify(&d, &row, date, start)[0].0, Issue::Missing);
        row.approved_leave_units = 1;
        assert!(classify(&d, &row, date, start + Duration::hours(7)).is_empty());
        assert_eq!(
            classify(&d, &row, date, start + Duration::hours(8))[0].0,
            Issue::Missing
        );
        row.approved_leave_units = 2;
        assert!(classify(&d, &row, date, start + Duration::days(1)).is_empty());
        row.approved_leave_units = 0;
        row.scheduled_workday = false;
        assert!(classify(&d, &row, date, start + Duration::days(1)).is_empty());
        row.scheduled_workday = true;
        row.planned_shift = None;
        assert!(classify(&d, &row, date, start).is_empty());
        assert_eq!(
            classify(&d, &row, date, start + Duration::days(1))[0].0,
            Issue::Missing
        );
    }
    #[test]
    fn frozen_grace_and_end_determine_overlapping_flags() {
        let (mut d, mut row, date, start) = sample();
        d.calculations.policy.late_grace_minutes = 5;
        d.calculations.policy.undertime_grace_minutes = 0;
        let mut record = Attendance {
            company_id: d.company.id,
            id: Uuid::new_v4(),
            employee_id: row.employee.id,
            work_date: date,
            revision: 1,
            checked_in_at: start + Duration::minutes(11),
            checked_out_at: None,
            planned_shift: row.planned_shift.clone(),
            calculation_snapshot: None,
        };
        record.calculation_snapshot = Some(CalculationSnapshot::capture(&d, &record));
        row.attendance = Some(record);
        d.calculations.policy.late_grace_minutes = 30;
        let later = start + Duration::hours(9);
        assert_eq!(
            classify(&d, &row, date, start + Duration::hours(6)),
            vec![(Issue::Late, "Late arrival · 6 min".into())]
        );
        assert_eq!(classify(&d, &row, date, later)[0].0, Issue::Unclosed);
        row.attendance.as_mut().unwrap().checked_out_at = Some(start + Duration::hours(7));
        assert_eq!(
            classify(&d, &row, date, later)[1],
            (Issue::Early, "Undertime · 60 min".into())
        );
        row.approved_leave_units = 1;
        assert_eq!(classify(&d, &row, date, later).len(), 1);
        assert_eq!(classify(&d, &row, date, later)[0].0, Issue::Review);
    }
}
