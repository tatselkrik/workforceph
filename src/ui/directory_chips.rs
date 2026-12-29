//! Filters describe the live directory only. Saved layouts and pins remain intact.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chip {
    Search,
    Status,
    Department,
    Employment,
    Location,
    List,
    All,
}

fn choice(data: &Snapshot, kind: EmploymentKind, f: EmploymentFilter) -> Option<String> {
    let label = match f {
        EmploymentFilter::All => return None,
        EmploymentFilter::NotSet => "Not set".to_owned(),
        EmploymentFilter::Choice(id) => {
            if kind
                .choices(data)
                .iter()
                .any(|c| c.company_id == data.company.id && c.id == id)
            {
                kind.display(data, Some(id))
            } else {
                "Unavailable".into()
            }
        }
    };
    Some(format!("{} · {label}", kind.label()))
}

fn chip(ui: &mut Ui, name: &str) -> bool {
    let mut caption: String = name.chars().take(34).collect();
    if caption.len() < name.len() {
        caption.push('…');
    }
    ui.add(
        egui::Button::new(format!("{caption}  ×"))
            .wrap_mode(egui::TextWrapMode::Extend)
            .selected(true)
            .corner_radius(12),
    )
    .on_hover_text(format!("Remove filter: {name}"))
    .clicked()
}

impl HrisApp {
    pub(super) fn directory_chips(&mut self, ui: &mut Ui) {
        let filters = [
            (
                Chip::List,
                match self.shortcuts.view {
                    shortcuts::View::All => None,
                    shortcuts::View::Pinned => Some("Pinned".into()),
                    shortcuts::View::Recent => Some("Recent".into()),
                },
            ),
            (
                Chip::Status,
                self.employee_status.map(|s| s.label().to_owned()),
            ),
            (
                Chip::Department,
                (!self.department.is_empty()).then(|| format!("Department · {}", self.department)),
            ),
            (
                Chip::Employment,
                choice(
                    &self.data,
                    EmploymentKind::EmploymentType,
                    self.employment_type_filter,
                ),
            ),
            (
                Chip::Location,
                choice(
                    &self.data,
                    EmploymentKind::WorkLocation,
                    self.work_location_filter,
                ),
            ),
            (
                Chip::Search,
                (!self.search.trim().is_empty())
                    .then(|| format!("Search · {}", self.search.trim())),
            ),
        ];
        let n = filters.iter().filter(|(_, v)| v.is_some()).count();
        if n == 0 {
            return;
        }
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (k, label) in filters {
                if let Some(name) = label
                    && chip(ui, &name)
                {
                    remove = Some(k);
                }
            }
            if n > 1
                && ui
                    .add(
                        egui::Button::new("Clear all")
                            .frame(false)
                            .wrap_mode(egui::TextWrapMode::Extend),
                    )
                    .on_hover_text("Show all accessible employees, including archived records.")
                    .clicked()
            {
                remove = Some(Chip::All);
            }
        });
        if let Some(which) = remove {
            self.remove_filter(which);
        }
    }

    fn remove_filter(&mut self, which: Chip) {
        let clear = |c| which == c || which == Chip::All;
        if clear(Chip::Search) {
            self.search.clear();
        }
        if clear(Chip::Department) {
            self.department.clear();
        }
        if clear(Chip::Status) {
            self.employee_status = None;
        }
        if clear(Chip::Employment) {
            self.employment_type_filter = EmploymentFilter::All;
        }
        if clear(Chip::Location) {
            self.work_location_filter = EmploymentFilter::All;
        }
        if clear(Chip::List) {
            self.shortcuts.view = shortcuts::View::All;
        }
        self.quick_view = Default::default();
        self.directory_page = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clearing_one_chip_keeps_the_others_and_clear_all_exits_pinned() {
        let ctx = egui::Context::default();
        let mut app = HrisApp::new(&eframe::CreationContext::_new_kittest(ctx));
        assert!(app.data.mode == Mode::Demo);
        app.shortcuts.view = shortcuts::View::Pinned;
        app.department = "Training".into();
        app.search = "Casey".into();
        app.employee_status = Some(EmployeeStatus::Active);
        app.employment_type_filter = EmploymentFilter::NotSet;
        app.directory_page.page = 3;
        app.remove_filter(Chip::Employment);
        assert!(app.employment_type_filter == EmploymentFilter::All);
        assert_eq!(app.directory_page.page, 0);
        assert!(
            app.shortcuts.view == shortcuts::View::Pinned
                && app.employee_status == Some(EmployeeStatus::Active)
        );
        assert_eq!(app.department, "Training");
        assert_eq!(app.search, "Casey");
        app.remove_filter(Chip::All);
        assert!(
            app.search.is_empty() && app.department.is_empty() && app.employee_status.is_none()
        );
        assert!(app.shortcuts.view == shortcuts::View::All);
    }
    #[test]
    fn a_removed_or_foreign_location_never_supplies_a_label() {
        let mut d = DemoStore::new().data;
        let k = EmploymentKind::WorkLocation;
        assert!(choice(&d, k, EmploymentFilter::All).is_none());
        assert_eq!(
            choice(&d, k, EmploymentFilter::NotSet).unwrap(),
            "Work location · Not set"
        );
        let f = EmploymentFilter::Choice(d.work_locations[0].id);
        assert!(
            choice(&d, k, f)
                .unwrap()
                .contains(&d.work_locations[0].name)
        );
        d.work_locations[0].company_id = Uuid::new_v4();
        assert_eq!(choice(&d, k, f).unwrap(), "Work location · Unavailable");
    }
}
