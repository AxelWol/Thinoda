use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use thinoda_app::{
    app::{Cmd, Services, ThinodaApp},
    i18n::t,
};
use thinoda_core::{Task, WorkCalendar};
use thinoda_platform::settings::{Language, Settings, ThemeMode};

// Keep the locale matrix in its own test executable: the UI language is process-wide.
#[test]
fn date_pickers_follow_work_calendar_in_every_language_and_appearance() {
    for language in Language::ALL {
        for theme in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System] {
            let mut app = ThinodaApp::new(
                Settings {
                    language,
                    theme,
                    ..Default::default()
                },
                Services::default(),
                &[],
            );
            app.exec(&egui::Context::default(), Cmd::New);
            let topic = app.doc().unwrap().view.primary().unwrap();
            let mut calendar = WorkCalendar::default();
            calendar
                .exceptions
                .insert("2026-10-27".parse().unwrap(), false);
            calendar
                .exceptions
                .insert("2026-10-31".parse().unwrap(), true);
            app.doc_mut()
                .unwrap()
                .doc
                .set_work_calendar(calendar)
                .unwrap();
            app.doc_mut()
                .unwrap()
                .doc
                .set_task(
                    topic,
                    Some(Task {
                        start_date: Some("2026-10-26".parse().unwrap()),
                        duration_days: Some(1),
                        ..Default::default()
                    }),
                )
                .unwrap();
            let mut h = Harness::builder()
                .with_size(egui::vec2(360.0, 640.0))
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            h.ctx
                .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
            let ctx = h.ctx.clone();
            h.state_mut().exec(&ctx, Cmd::TaskPlanning);
            let before = h.state().doc().unwrap().doc.workbook().clone();
            h.run_steps(3);
            let labels = thinoda_app::i18n::calendar_labels();
            assert_eq!(
                labels
                    .weekdays
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                7
            );
            h.query_all_by_role_and_label(egui::Role::Button, t("Open calendar"))
                .next()
                .unwrap()
                .click();
            h.run_steps(3);
            for day in ["2026-10-27", "2026-10-25"] {
                let label = format!("{day}, {}", t("Non-working day"));
                let disabled = h.get_by_label(&label);
                assert!(h.ctx.content_rect().contains_rect(disabled.rect()));
                disabled.click();
                h.run_steps(2);
                assert!(
                    egui::Popup::is_any_open(&h.ctx),
                    "calendar dismissed after unavailable {day}, {language:?}/{theme:?}"
                );
            }
            h.get_by_label("2026-10-31").click();
            h.run_steps(2);
            let due_date = h.get_by_role_and_label(egui::Role::TextInput, t("Due date"));
            due_date.click();
            due_date.type_text("2026-10-31");
            h.run_steps(2);
            assert_eq!(
                h.get_by_role_and_label(egui::Role::TextInput, t("Due date"))
                    .value()
                    .as_deref(),
                Some("2026-10-31"),
                "due-date input must be accepted before navigating, {language:?}/{theme:?}"
            );
            h.query_all_by_role_and_label(egui::Role::Button, t("Open calendar"))
                .nth(1)
                .unwrap()
                .click();
            h.run_steps(2);
            h.get_by_label(t("Next month")).click();
            h.run_steps(2);
            h.get_by_label("2026-11-02").click();
            h.run_steps(2);
            assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
            h.get_by_role_and_label(egui::Role::Button, t("Apply"))
                .click();
            h.run_steps(2);
            assert_eq!(
                h.state().doc().unwrap().doc.sheet().scheduling.tasks[&topic].start_date,
                Some("2026-10-31".parse().unwrap())
            );
            assert_eq!(
                h.state()
                    .doc()
                    .unwrap()
                    .doc
                    .sheet()
                    .compute_schedule()
                    .unwrap()[&topic]
                    .finish_date,
                Some("2026-11-02".parse().unwrap())
            );
            ctx.set_embed_viewports(true);
            h.state_mut().zen = true;
            let (size, scale) = match theme {
                ThemeMode::Light => (egui::vec2(320.0, 240.0), 2.0),
                ThemeMode::Dark => (egui::vec2(480.0, 600.0), 1.5),
                ThemeMode::System => (egui::vec2(1080.0, 720.0), 1.0),
            };
            h.state_mut().settings.ui_scale = scale;
            h.run_steps(3);
            h.set_size(size);
            h.state_mut().exec(&ctx, Cmd::Gantt);
            h.run_steps(6);
            let title = h.state().doc().unwrap().doc.sheet().topics[&topic]
                .title
                .clone();
            let progress = format!("{}: {title}", t("Progress"));
            for (role, label) in [
                (Role::Button, t("Add task")),
                (Role::Button, t("Work Calendar")),
                (Role::Button, t("Print")),
                (Role::Button, t("Export")),
                (Role::Button, title.as_str()),
                (Role::Slider, &progress),
            ] {
                h.get_by_role_and_label(role, label).focus();
                h.run_steps(8);
                let rect = h.get_by_role_and_label(role, label).rect();
                assert!(
                    ctx.content_rect().contains_rect(rect),
                    "{language:?} {size:?}: {label} {rect:?}"
                );
            }
            if let Some(menu) = h.query_by_role_and_label(Role::Button, t("Timeline zoom")) {
                menu.click();
                h.run_steps(4);
            }
            let fit = h.get_by_role_and_label(Role::Button, t("Fit timeline"));
            assert!(ctx.content_rect().contains_rect(fit.rect()));
            fit.click();
            h.run_steps(4);
            if egui::Popup::is_any_open(&ctx) {
                h.key_press(egui::Key::Escape);
                h.run_steps(3);
            }
            h.get_by_role_and_label(Role::Button, t("Close Window"))
                .click();
            h.run_steps(4);
            assert!(h.query_by_label(t("Add task")).is_none());
            h.state_mut().doc_mut().unwrap().doc.undo();
            assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        }
    }
}
