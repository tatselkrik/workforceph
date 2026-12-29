//! Workspace shortcuts use the same access checks and navigation as the sidebar.
use super::*;
use egui::Key;

const PAGES: [(Key, Page); 9] = [
    (Key::Num1, Page::Overview),
    (Key::Num2, Page::Employees),
    (Key::Num3, Page::Attendance),
    (Key::Num4, Page::Leave),
    (Key::Num5, Page::Calendar),
    (Key::Num6, Page::Services),
    (Key::Num7, Page::Hiring),
    (Key::Num8, Page::Reports),
    (Key::Num9, Page::Notifications),
];

fn permitted(data: &Snapshot, page: Page) -> bool {
    data.mode != Mode::SignedOut
        && data.access.uses_desktop()
        && search_index::permitted(data, search_index::Target::Page(page))
        && crate::desktop::Product::Hris.visible(page, data)
}

fn pressed(ctx: &egui::Context, mods: egui::Modifiers, key: Key) -> bool {
    ctx.input_mut(|input| {
        input.events.iter().any(|event| matches!(event, egui::Event::Key {
            key: actual, pressed:true, repeat:false, modifiers,..} if *actual==key && *modifiers==mods))
            && input.consume_key(mods, key)
    })
}

fn destination(ctx: &egui::Context, data: &Snapshot) -> Option<Page> {
    if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
        return None;
    }
    PAGES.into_iter().find_map(|(key, page)| {
        (pressed(ctx, egui::Modifiers::ALT, key) && permitted(data, page)).then_some(page)
    })
}

impl HrisApp {
    pub(super) fn keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.desktop.product != crate::desktop::Product::Hris
            || !self.can_open_employee_finder()
            || self.employee_finder.is_some()
            || (self.page == Page::Employees && self.directory_views.editing())
            || (self.page == Page::Overview && self.overview_layout.editing())
            || self.review_queue_has_draft()
            || self.my_work_has_draft()
        {
            self.shortcut_help = false;
            return;
        }
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        if pressed(ctx, egui::Modifiers::NONE, Key::F1) {
            self.shortcut_help = !self.shortcut_help;
        } else if !self.shortcut_help
            && let Some(page) = destination(ctx, &self.data)
            && page != self.page
        {
            self.navigate(page, ctx);
        }
    }

    pub(super) fn show_shortcut_help(&mut self, ctx: &egui::Context) {
        if !self.shortcut_help {
            return;
        }
        let response = egui::Modal::new(egui::Id::unique("hr-keyboard-help")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Keyboard shortcuts");
            ui.add_space(8.0);
            egui::Grid::new("permitted-shortcuts")
                .spacing([26.0, 7.0])
                .show(ui, |ui| {
                    ui.strong("Ctrl+K");
                    ui.label("Search");
                    ui.end_row();
                    for (idx, (_, page)) in PAGES.iter().enumerate() {
                        if permitted(&self.data, *page) {
                            ui.strong(format!("Alt+{}", idx + 1));
                            ui.label(page.title());
                            ui.end_row();
                        }
                    }
                    ui.strong("F1");
                    ui.label("Show or hide this guide");
                    ui.end_row();
                });
            ui.separator();
            ui.small("Finish editing before switching pages.");
            ui.add_space(6.0);
            ui.button("Close").clicked()
        });
        if response.should_close() || response.inner {
            self.shortcut_help = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn simulate(
        data: &Snapshot,
        key: Key,
        modifiers: egui::Modifiers,
        repeat: bool,
        focus: bool,
    ) -> Option<Page> {
        let ctx = egui::Context::default();
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers,
                }],
                focused: true,
                ..Default::default()
            },
            |ui| {
                if focus {
                    ui.text_edit_singleline(&mut String::new()).request_focus();
                }
                result = result.or_else(|| destination(&ctx, data));
            },
        );
        output.textures_delta.clear();
        result
    }

    #[test]
    fn shortcuts_require_exact_keys_and_leave_text_input_alone() {
        let data = DemoStore::new().data;
        let alt = egui::Modifiers::ALT;
        assert_eq!(
            simulate(&data, Key::Num2, alt, false, false),
            Some(Page::Employees)
        );
        assert_eq!(simulate(&data, Key::Num2, alt, false, true), None);
        assert_eq!(
            simulate(&data, Key::Num2, alt | egui::Modifiers::SHIFT, false, false),
            None
        );
        assert_eq!(
            simulate(&data, Key::Num2, alt | egui::Modifiers::CTRL, false, false),
            None
        );
    }

    #[test]
    fn hidden_and_signed_out_destinations_are_unavailable() {
        let mut data = DemoStore::new().data;
        data.access.role = crate::access::Role::Manager;
        data.access.employee_id = Some(data.employees[3].id);
        assert_eq!(
            simulate(&data, Key::Num7, egui::Modifiers::ALT, false, false),
            None
        );
        assert!(permitted(&data, Page::Attendance));
        data.mode = Mode::SignedOut;
        for (_, page) in PAGES {
            assert!(!permitted(&data, page));
        }
    }
}
