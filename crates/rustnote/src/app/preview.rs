//! Settled screenshot fixtures. Production never installs this callback.

use super::*;
use crate::preview::Shot;

impl State {
    pub(super) fn capture(&mut self, ui: &App, name: &str) {
        self.mode = Mode::Preview;
        self.roster = mock::roster();
        if name == "home-es-narrow" {
            self.roster[0].children[0].name = "María de los Ángeles Valenzuela Fernández".into();
            self.roster[0].establishment = "Instituto Internacional de Enseñanza Secundaria".into();
        }
        ui.set_platform_font_base(if name == "home-es-narrow" { 8.0 } else { 12.0 });
        self.default_account = "student".into();
        self.select_scope(ui, "student".into(), Some("lea".into()));
        self.data = self.scope.as_ref().map(mock::snapshot);
        self.account_management = false;
        self.day_list = false;
        self.periods.insert(PeriodTab::Reports, "p0".into());
        self.appearance.mode = if name == "home-dark" { 2 } else { 0 };
        let language = std::env::var("RUSTNOTE_LANG").unwrap_or_else(|_| "fr".into());
        self.apply_locale(
            ui,
            match name {
                "home-en" => "en",
                "home-es-narrow" => "es",
                _ => &language,
            },
        );
        self.apply_appearance(ui);
        let destination = match name {
            "timetable-day" | "timetable-empty" | "lesson-sheet" => "timetable",
            "homework-sheet" => "homework",
            "grade-detail" | "grades-narrow" | "assessment" => "grades",
            "skill-sheet" => "skills",
            "report-detail" => "reports",
            "attendance-sheet" => "attendance",
            "thread" | "compose" => "messages",
            "article" => "news",
            "document-sheet" => "documents",
            _ if view::DESTINATIONS.iter().any(|(id, _)| *id == name) => name,
            _ => "home",
        };
        self.navigate(ui, destination, false);
        let session = ui.global::<Session>();
        match name {
            "welcome" | "setup-address" | "setup-space" | "credentials" | "setup-success" => self
                .setup(
                    ui,
                    match name {
                        "setup-address" => "address",
                        "setup-space" => "space",
                        "setup-success" => "success",
                        other => other,
                    },
                ),
            "setup-search" => {
                self.setup = "search".into();
                self.set_establishments(ui, mock::preview_establishments());
            }
            "setup-scan" => {
                self.setup(ui, "welcome");
                self.setup(ui, "qr");
            }
            "setup-error" => {
                self.setup(ui, "credentials");
                self.setup_error = Some("wrong-credentials");
            }
            "offline" => {
                self.reads.insert(
                    self.week_key(0),
                    ReadState {
                        error: Some(ProviderError::Offline),
                        freshness: Some(Freshness::Stale {
                            fetched_at: chrono::Utc::now() - chrono::Duration::minutes(42),
                            cause: Some(ProviderError::Offline),
                        }),
                        ..ReadState::default()
                    },
                );
            }
            "timetable-day" => self.day_list = true,
            "timetable-empty" => self.week = -2,
            "lesson-sheet" | "lesson-share" => {
                self.open_record(ui, "lesson", "l0-3-1", false);
            }
            "homework-sheet" => {
                self.open_record(ui, "homework", "h1", false);
            }
            "home-notices" => {
                if let Some(data) = self.data.as_mut() {
                    data.outside_connection_hours = true;
                    data.documents_to_sign = 2;
                }
            }
            "assessment" => {
                self.open_record(ui, "grade", "p1/s0", false);
                self.open_record(ui, "assessment", "assessment/p1/s0/g1-0-0", false);
            }
            "grades-narrow" => {
                self.filter = 1;
                if let Some(data) = self.data.as_mut() {
                    let subjects = &mut data.grades[1].subjects;
                    subjects[0].grades[0].mark = GradeMark::NotReturnedZero;
                    subjects[1].grades[3].mark = GradeMark::Congratulations;
                    subjects[2].grades[2].mark = GradeMark::Absent;
                }
            }
            "grade-detail" => {
                self.open_record(ui, "grade", "p1/s0", false);
            }
            "skill-sheet" => {
                self.open_record(ui, "skills", "p1/s0", false);
            }
            "report-detail" | "report-share" => {
                self.open_record(ui, "reports", "p0", false);
            }
            "attendance-sheet" => {
                self.open_record(ui, "attendance", "a1", false);
            }
            "thread" => {
                self.open_record(ui, "messages", "thread-0", false);
            }
            "compose" => self.compose(ui, "t0", false),
            "article" => {
                self.open_record(ui, "news", "news-0", false);
            }
            "document-sheet" => {
                self.open_record(ui, "documents", "document-0", false);
            }
            "home-safe-area" => {
                // A status bar of 28 and a navigation bar of 24 logical pixels.
                ui.set_safe_top(28.0);
                ui.set_safe_bottom(24.0);
            }
            "drawer" => session.set_drawer(true),
            "account" => self.sheets.push(Sheet::Account),
            "account-parent" => self.select_scope(ui, "parent".into(), None),
            _ => {}
        };
        // As the interface stands once the platform opened a file from the
        // record: the record offers to share it.
        if matches!(name, "report-share" | "lesson-share") {
            session.set_file_shareable(true);
        }
        self.render(ui);
        self.reproject_overlays(ui);
        match name {
            "loading" => session.set_loading(true),
            "error" => {
                session.set_error(t("resource-unavailable"));
                session.set_can_retry(true);
            }
            _ => {}
        }
    }
}

/// Lists deterministic page states for the headless renderer.
pub fn preview_pages() -> Vec<Shot> {
    [
        "home",
        "home-dark",
        "home-notices",
        "home-en",
        "home-es-narrow",
        "home-safe-area",
        "drawer",
        "timetable",
        "timetable-day",
        "timetable-empty",
        "lesson-sheet",
        "lesson-share",
        "homework",
        "homework-sheet",
        "grades",
        "grades-narrow",
        "grade-detail",
        "assessment",
        "skills",
        "skill-sheet",
        "reports",
        "report-detail",
        "report-share",
        "attendance",
        "attendance-sheet",
        "messages",
        "thread",
        "compose",
        "news",
        "article",
        "menus",
        "teachers",
        "agenda",
        "lesson-log",
        "contents-resources",
        "documents",
        "digital-textbooks",
        "pedagogical-forums",
        "document-sheet",
        "identity",
        "settings",
        "account",
        "account-parent",
        "welcome",
        "setup-scan",
        "setup-search",
        "setup-address",
        "setup-space",
        "credentials",
        "setup-error",
        "setup-success",
        "loading",
        "offline",
        "error",
    ]
    .into_iter()
    .map(|name| {
        let mut shot = Shot::new(name);
        if matches!(name, "home-es-narrow" | "grades-narrow") {
            shot.width = 320;
            shot.height = 640;
        }
        shot
    })
    .collect()
}

/// Installs the preview controller and prepares one named settled frame.
pub fn prepare_preview(ui: &App, page: &str) {
    if let Err(error) = setup_controller(ui, Arc::new(MockProvider::default()), Mode::Preview, None)
    {
        log::error!("preview initialization failed: {error:#}");
        return;
    }
    ui.global::<Backend>().invoke_capture(page.into());
}
