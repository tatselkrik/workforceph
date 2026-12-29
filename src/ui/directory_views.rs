//! Directory preferences. Resolve saved filters only against the live, visible directory.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Column {
    #[default]
    Department,
    Job,
    Employment,
    Location,
    Leave,
    Joined,
}

impl Column {
    const ALL: [Self; 6] = [
        Self::Department,
        Self::Job,
        Self::Employment,
        Self::Location,
        Self::Leave,
        Self::Joined,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Department => "Department",
            Self::Job => "Job title",
            Self::Employment => "Employment",
            Self::Location => "Location",
            Self::Leave => "Annual leave",
            Self::Joined => "Date joined",
        }
    }
    pub(super) fn lines(self, data: &Snapshot, e: &Employee) -> (String, String) {
        match self {
            Self::Department => (e.department.clone(), e.job_title.clone()),
            Self::Job => (e.job_title.clone(), e.department.clone()),
            Self::Employment => (
                EmploymentKind::EmploymentType.display(data, e.employment_type_id),
                EmploymentKind::WorkLocation.display(data, e.work_location_id),
            ),
            Self::Location => (
                EmploymentKind::WorkLocation.display(data, e.work_location_id),
                EmploymentKind::EmploymentType.display(data, e.employment_type_id),
            ),
            Self::Leave => (
                HrisApp::directory_balance(data, e, data.company.today()),
                format!("Joined {}", directory_start(e)),
            ),
            Self::Joined => (directory_start(e), String::new()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Sort {
    #[default]
    Original,
    Name,
    Code,
    Department,
    Job,
    Employment,
    Location,
    Joined,
    Status,
}
impl Sort {
    const ALL: [Self; 9] = [
        Self::Original,
        Self::Name,
        Self::Code,
        Self::Department,
        Self::Job,
        Self::Employment,
        Self::Location,
        Self::Joined,
        Self::Status,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Original => "Default order",
            Self::Name => "Name",
            Self::Code => "Employee code",
            Self::Department => "Department",
            Self::Job => "Job title",
            Self::Employment => "Employment type",
            Self::Location => "Work location",
            Self::Joined => "Date joined",
            Self::Status => "Status",
        }
    }
    fn key(self, data: &Snapshot, e: &Employee) -> String {
        match self {
            Self::Original => String::new(),
            Self::Name => e.full_name.clone(),
            Self::Code => e.employee_code.clone(),
            Self::Department => e.department.clone(),
            Self::Job => e.job_title.clone(),
            Self::Employment | Self::Location => {
                let kind = if self == Self::Employment {
                    EmploymentKind::EmploymentType
                } else {
                    EmploymentKind::WorkLocation
                };
                kind.choices(data)
                    .iter()
                    .find(|v| v.company_id == data.company.id && Some(v.id) == kind.assignment(e))
                    .map(|v| v.name.clone())
                    .unwrap_or_default()
            }
            Self::Joined => e.joined_on.map(|d| d.to_string()).unwrap_or_default(),
            Self::Status => e.status.label().into(),
        }
        .trim()
        .to_lowercase()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    pub(super) columns: Vec<Column>,
    sort: Sort,
    descending: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            columns: vec![Column::Department, Column::Employment, Column::Leave],
            sort: Sort::Original,
            descending: false,
        }
    }
}
impl Layout {
    fn valid(&self) -> bool {
        self.columns.len() <= 3
            && self
                .columns
                .iter()
                .enumerate()
                .all(|(i, c)| !self.columns[..i].contains(c))
    }
    pub(super) fn sort(&self, data: &Snapshot, rows: &mut Vec<&Employee>) {
        if self.sort == Sort::Original {
            return;
        }
        rows.sort_by_cached_key(|e| {
            let k = self.sort.key(data, e);
            let missing = k.is_empty();
            let tie = (
                e.full_name.to_lowercase(),
                e.employee_code.to_lowercase(),
                e.id,
            );
            if self.descending {
                (missing, None, Some(std::cmp::Reverse(k)), tie)
            } else {
                (missing, Some(k), None, tie)
            }
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    name: String,
    layout: Layout,
    status: Option<EmployeeStatus>,
    department: Option<[u8; 32]>,
    employment: EmploymentFilter,
    location: EmploymentFilter,
}
fn department_id(name: &str) -> [u8; 32] {
    Sha256::digest(name.as_bytes()).into()
}
const LIMIT: usize = 10;
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 36
        && !name.chars().any(char::is_control)
}
fn load(path: &Path) -> io::Result<Vec<View>> {
    let mut bytes = Vec::new();
    match fs::File::open(path) {
        Ok(f) => {
            f.take(32769).read_to_end(&mut bytes)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    }
    if bytes.len() <= 32768
        && let Ok(views) = serde_json::from_slice::<Vec<View>>(&bytes)
        && views.len() <= LIMIT
        && views.iter().enumerate().all(|(i, v)| {
            v.layout.valid()
                && valid_name(&v.name)
                && !views[..i]
                    .iter()
                    .any(|old| old.name.to_lowercase() == v.name.to_lowercase())
        })
    {
        return Ok(views);
    }
    Err(io::ErrorKind::InvalidData.into())
}

#[derive(Default)]
pub(super) struct State {
    owner: Option<[u8; 32]>,
    file: Option<PathBuf>,
    saved: Vec<View>,
    pub(super) layout: Layout,
    open: bool,
    name: String,
    notice: Option<&'static str>,
    confirm: Option<Change>,
}
impl State {
    pub(super) fn editing(&self) -> bool { self.open }

    pub(super) fn sync(&mut self, data: &Snapshot) {
        let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        self.sync_at(data, root.as_deref());
    }
    fn sync_at(&mut self, data: &Snapshot, root: Option<&Path>) {
        let owner =
            overview_layout::owner(data).filter(|_| workspaces::people_directory(&data.access));
        if self.owner == owner && owner.is_some() {
            return;
        }
        *self = Self {
            owner,
            ..Self::default()
        };
        let Some(key) = owner else {
            return;
        };
        if data.mode == Mode::Demo {
            return;
        }
        if let Some(dir) = root.filter(|p| p.is_absolute()) {
            let file = dir
                .join("HRIS Desktop")
                .join("directory")
                .join(format!("{:x}.json", Sha256::digest(key)));
            if let Ok(views) = load(&file) {
                self.saved = views;
                self.file = Some(file);
                return;
            }
        }
        self.notice = Some("Could not read saved views. Existing files will stay untouched.");
    }
    fn commit(&mut self, views: Vec<View>) -> bool {
        if let Some(file) = &self.file
            && !load(file).is_ok_and(|views| views == self.saved)
        {
            self.notice =
                Some("Saved views changed on this PC. Sign in again to reload them before saving.");
            return false;
        }
        if self.owner.is_none() {
            return false;
        }
        if let Some(file) = &self.file
            && save_local_preference(file, |f| f.write_all(&serde_json::to_vec(&views)?)).is_err()
        {
            self.notice = Some("Could not save changes. Your saved views are unchanged.");
            return false;
        }
        self.saved = views;
        self.name.clear();
        self.confirm = None;
        self.notice = None;
        true
    }
    fn edit_columns(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Sort by");
            egui::ComboBox::from_id_salt("directory-sort")
                .selected_text(self.layout.sort.label())
                .show_ui(ui, |ui| {
                    for key in Sort::ALL {
                        ui.selectable_value(&mut self.layout.sort, key, key.label());
                    }
                });
            if self.layout.sort != Sort::Original
                && ui
                    .button(if self.layout.descending {
                        "Descending ↓"
                    } else {
                        "Ascending ↑"
                    })
                    .clicked()
            {
                self.layout.descending = !self.layout.descending;
            }
            if ui.button("Reset layout").clicked() {
                self.layout = Layout::default();
            }
        });
        ui.small(
            "Select up to three columns in order. Deselect a column to make room. Narrow lists show fewer columns.",
        );
        ui.horizontal_wrapped(|ui| {
            for c in Column::ALL {
                let cols = &mut self.layout.columns;
                let i = cols.iter().position(|&v| v == c);
                let label = i.map_or_else(
                    || c.label().to_owned(),
                    |i| format!("{} · {}", i + 1, c.label()),
                );
                if ui
                    .add_enabled(
                        i.is_some() || cols.len() < 3,
                        egui::Button::selectable(i.is_some(), label),
                    )
                    .clicked()
                {
                    if let Some(i) = i {
                        cols.remove(i);
                    } else {
                        cols.push(c);
                    }
                }
            }
        });
    }
    fn saved_view_editor(&mut self, ui: &mut Ui, mut current: View) {
        self.edit_columns(ui);
        current.layout = self.layout.clone();
        ui.separator();
        let storage = if self.file.is_some() {
            "On this PC"
        } else {
            "This session only"
        };
        ui.small(format!("{storage} · Saves columns, sort order and filters. Search, pinned and recent lists stay separate."));
        ui.horizontal_wrapped(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.name)
                .id(egui::Id::unique("directory-view-name"))
                .hint_text("View name")
                .char_limit(36)
                .desired_width(165.);
            if ui.add(edit).changed() {
                self.confirm = None;
            }
            current.name = self.name.trim().to_owned();
            let exists = self
                .saved
                .iter()
                .position(|v| v.name.to_lowercase() == current.name.to_lowercase());
            if let Some(i) = exists {
                if ui
                    .add_enabled(self.saved[i] != current, egui::Button::new("Update view"))
                    .clicked()
                {
                    self.confirm = Some(Change::Replace(i, current.clone()));
                }
            } else if ui
                .add_enabled(
                    valid_name(&current.name) && self.saved.len() < LIMIT,
                    egui::Button::new("Save view"),
                )
                .clicked()
            {
                let mut next = self.saved.clone();
                next.push(current.clone());
                self.commit(next);
            }
            if !self.saved.is_empty() {
                ui.menu_button("Remove view", |ui| {
                    for (i, v) in self.saved.iter().enumerate() {
                        if ui.button(&v.name).clicked() {
                            self.confirm = Some(Change::Remove(i));
                            ui.close();
                        }
                    }
                });
            }
            if ui.button("Done").clicked() {
                self.open = false;
                self.confirm = None;
            }
        });
        if self.saved.len() == LIMIT {
            ui.small("Ten views saved. Update or remove a view to make a change.");
        }
        if let Some(change) = self.confirm.clone() {
            let (i, action) = match &change {
                Change::Remove(i) => (*i, "Remove"),
                Change::Replace(i, snapshot) if *snapshot == current => (*i, "Replace"),
                Change::Replace(..) => {
                    self.confirm = None;
                    return;
                }
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{action} “{}”?", self.saved[i].name));
                if ui.button(action).clicked() {
                    let mut next = self.saved.clone();
                    match change {
                        Change::Remove(_) => {
                            next.remove(i);
                        }
                        Change::Replace(_, snapshot) => next[i] = snapshot,
                    }
                    self.commit(next);
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
            });
        }
    }

    #[cfg(feature = "qa-screenshot")]
    pub(super) fn preview(&mut self) {
        if std::env::var("HRIS_PREVIEW_FORM").as_deref() != Ok("directory-layout") {
            return;
        }
        self.open = true;
        self.layout = Layout {
            columns: vec![Column::Location, Column::Job, Column::Joined],
            sort: Sort::Joined,
            descending: true,
        };
        self.saved.push(View {
            name: "Recent hires".into(),
            layout: self.layout.clone(),
            status: Some(EmployeeStatus::Active),
            department: None,
            employment: EmploymentFilter::All,
            location: EmploymentFilter::All,
        });
    }
}

#[derive(Clone)]
enum Change {
    Remove(usize),
    Replace(usize, View),
}

impl View {
    fn resolve(&self, data: &Snapshot) -> Option<String> {
        for (kind, filter) in [
            (EmploymentKind::EmploymentType, self.employment),
            (EmploymentKind::WorkLocation, self.location),
        ] {
            if let EmploymentFilter::Choice(id) = filter
                && !kind
                    .choices(data)
                    .iter()
                    .any(|option| option.id == id && option.company_id == data.company.id)
            {
                return None;
            }
        }
        match self.department {
            None => Some(String::new()),
            Some(key) => data
                .employees
                .iter()
                .find(|e| {
                    search_index::employee_visible(data, e) && department_id(&e.department) == key
                })
                .map(|e| e.department.clone()),
        }
    }
}
impl HrisApp {
    pub(super) fn directory_view_controls(&mut self, ui: &mut Ui) -> bool {
        let state = &mut self.directory_views;
        if state.owner.is_none() {
            return false;
        }
        let before = state.layout.clone();
        let mut apply = None;
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut state.open, "Columns & views");
            if state.layout.sort != Sort::Original {
                ui.small(format!(
                    "{} {}",
                    state.layout.sort.label(),
                    if state.layout.descending {
                        "↓"
                    } else {
                        "↑"
                    }
                ));
            }
            for (i, v) in state.saved.iter().enumerate() {
                let active = state.layout == v.layout
                    && self.employee_status == v.status
                    && self.employment_type_filter == v.employment
                    && self.work_location_filter == v.location
                    && v.department
                        == (!self.department.is_empty()).then(|| department_id(&self.department));
                if ui.selectable_label(active, &v.name).clicked() {
                    apply = Some(i);
                }
            }
        });
        if state.open {
            let current = View {
                name: String::new(),
                layout: state.layout.clone(),
                status: self.employee_status,
                department: (!self.department.is_empty()).then(|| department_id(&self.department)),
                employment: self.employment_type_filter,
                location: self.work_location_filter,
            };
            Frame::group(ui.style()).show(ui, |ui| state.saved_view_editor(ui, current));
        }
        let mut changed = before != state.layout;
        if let Some(i) = apply {
            let v = &state.saved[i];
            if let Some(department) = v.resolve(&self.data) {
                self.department = department;
                self.employee_status = v.status;
                self.employment_type_filter = v.employment;
                self.work_location_filter = v.location;
                state.layout = v.layout.clone();
                state.name = v.name.clone();
                state.open = false;
                state.confirm = None;
                state.notice = None;
                changed = true;
            } else {
                state.notice =
                    Some("A saved filter is no longer available. Your current view is unchanged.");
            }
        }
        if let Some(message) = state.notice {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> View {
        View {
            name: "Team".into(),
            status: Some(EmployeeStatus::Active),
            department: None,
            employment: EmploymentFilter::NotSet,
            location: EmploymentFilter::All,
            layout: Layout {
                sort: Sort::Joined,
                descending: true,
                ..Default::default()
            },
        }
    }

    #[test]
    fn missing_dates_stay_last_and_equal_dates_use_name_before_paging() {
        let data = DemoStore::new().data;
        let mut list = vec![data.employees[0].clone(); 4];
        for (e, (name, year)) in
            list.iter_mut()
                .zip([("Zed", 2025), ("Missing", 0), ("Amy", 2025), ("Bea", 2024)])
        {
            e.full_name = name.into();
            e.joined_on = (year > 0).then(|| NaiveDate::from_ymd_opt(year, 1, 1).unwrap());
        }
        let mut rows = list.iter().collect::<Vec<_>>();
        let mut layout = sample().layout;
        layout.sort(&data, &mut rows);
        assert_eq!(
            rows.iter()
                .map(|e| e.full_name.as_str())
                .collect::<Vec<_>>(),
            ["Amy", "Zed", "Bea", "Missing"]
        );
        layout.descending = false;
        layout.sort(&data, &mut rows);
        assert_eq!(
            rows.iter()
                .map(|e| e.full_name.as_str())
                .collect::<Vec<_>>(),
            ["Bea", "Amy", "Zed", "Missing"]
        );
        layout.sort = Sort::Original;
        rows.reverse();
        layout.sort(&data, &mut rows);
        assert_eq!(rows[0].full_name, "Missing");
    }

    #[test]
    fn unavailable_filters_cannot_silently_broaden_a_view() {
        let mut data = DemoStore::new().data;
        let mut view = sample();
        let id = Uuid::new_v4().to_string();
        data.employees[0].department = id.clone();
        view.department = Some(department_id(&id));
        assert_eq!(view.resolve(&data), Some(id.clone()));
        assert!(!serde_json::to_string(&view).unwrap().contains(&id));
        data.employees[0].company_id = Uuid::new_v4();
        assert!(view.resolve(&data).is_none());
        view.department = None;
        view.location = EmploymentFilter::Choice(Uuid::new_v4());
        assert!(view.resolve(&data).is_none());
    }

    #[test]
    fn personal_views_round_trip_and_clear_on_account_change_or_sign_out() {
        let mut data = DemoStore::new().data;
        data.mode = Mode::Supabase;
        data.access.user_id = Uuid::new_v4();
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let mut state = State::default();
        state.sync_at(&data, Some(&root));
        assert!(state.commit(vec![sample()]));
        let path = state.file.clone().unwrap();
        let mut loaded = State::default();
        loaded.sync_at(&data, Some(&root));
        assert_eq!(loaded.saved, vec![sample()]);
        data.access.user_id = Uuid::new_v4();
        loaded.sync_at(&data, Some(&root));
        assert!(loaded.saved.is_empty());
        assert_ne!(loaded.file, Some(path.clone()));
        data.mode = Mode::SignedOut;
        state.sync_at(&data, Some(&root));
        assert!(state.saved.is_empty() && state.file.is_none());
        for invalid in [
            vec![sample(), sample()],
            vec![View {
                layout: Layout {
                    columns: vec![Column::Job, Column::Job],
                    ..Layout::default()
                },
                ..sample()
            }],
        ] {
            fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
            assert!(load(&path).is_err());
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(root.join("HRIS Desktop/directory")).unwrap();
        fs::remove_dir(root.join("HRIS Desktop")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn demo_does_not_write_a_preference_file() {
        let data = DemoStore::new().data;
        let mut state = State::default();
        state.sync_at(&data, Some(&std::env::temp_dir()));
        assert!(state.file.is_none());
        assert!(state.commit(vec![sample()]));
        assert_eq!(state.saved, vec![sample()]);
    }
}
