//! Route changes, setup forms, and school actions handled on the event thread.

use std::{ffi::OsStr, path::Path};

use super::{worker::WriteReceipt, *};
use slint::Model;
use url::Url;

impl State {
    pub(super) fn enter_demo(&mut self, ui: &App) {
        if self.mode == Mode::Demo {
            return;
        }
        self.startup = None;
        self.links.stop();
        self.pending_intent = None;
        // An outstanding live command may complete, but cannot update the demo
        // even if the two providers use the same account and record IDs.
        self.writes.clear();
        self.uncertain_sends.clear();
        self.temporary_account = None;
        self.sign_ins.clear();
        self.remembered_children.clear();
        self.mode = Mode::Demo;
        self.provider = Arc::new(MockProvider::new(self.demo_condition));
        self.roster = mock::roster();
        self.default_account = "student".into();
        self.select_scope(ui, "student".into(), Some("lea".into()));
    }

    fn close_detail(&mut self, ui: &App, animate: bool) {
        self.clear_file(ui);
        self.detail = None;
        self.draft = None;
        self.compose_error = None;
        self.sim_open = false;
        self.sim_score.clear();
        self.sim_out_of = "20".into();
        self.sim_weight = "1".into();
        let session = ui.global::<Session>();
        session.set_file_loading(false);
        session.set_detail_page(DetailKind::None);
        self.detail_exit.stop();
        if animate && !self.appearance.reduce_motion() {
            let weak = ui.as_weak();
            self.detail_exit.start(
                TimerMode::SingleShot,
                Duration::from_millis(300),
                move || {
                    if let Some(ui) = weak.upgrade() {
                        let session = ui.global::<Session>();
                        session.set_retained_detail_page(DetailKind::None);
                        session.set_detail(Detail::default());
                        session.set_subject(SharedString::default());
                        session.set_message(SharedString::default());
                        session.set_recipient(SharedString::default());
                    }
                },
            );
        } else {
            session.set_retained_detail_page(DetailKind::None);
            session.set_detail(Detail::default());
            session.set_subject(SharedString::default());
            session.set_message(SharedString::default());
            session.set_recipient(SharedString::default());
        }
    }

    pub(super) fn clear_overlays(&mut self, ui: &App) {
        self.sheets.clear();
        self.close_detail(ui, false);
        let session = ui.global::<Session>();
        session.set_drawer(false);
        self.sheet_exit.stop();
        session.set_sheet(Detail::default());
        session.set_sheet_open(false);
        session.set_sheet_origin(Default::default());
        session.set_replying(false);
        session.set_sending(false);
        session.set_send_uncertain(false);
        session.set_file_loading(false);
    }

    /// Shows a top-level page in the place of the other, at once and with
    /// its data.
    ///
    /// The pages used to fade: the one left went to half its opacity for a
    /// fixed 100 ms, then the other came in over 250 ms. The first frame of
    /// a page takes longer than that to draw, so the page that left stayed
    /// half faded until then and the one that arrived was never seen fading
    /// in. Both read as a broken transition. The indicator of the navigation
    /// bar still moves from one destination to the other.
    pub(super) fn transition(&mut self, ui: &App, destination: &str) {
        if !self.valid_destination(destination) {
            return;
        }
        self.pending_route = None;
        self.navigate(ui, destination, true);
    }

    pub(super) fn valid_destination(&self, destination: &str) -> bool {
        self.allowed(destination) && view::DESTINATIONS.iter().any(|(id, _)| *id == destination)
    }

    pub(super) fn navigate(&mut self, ui: &App, destination: &str, push: bool) {
        if !self.valid_destination(destination) {
            return;
        }
        self.clear_overlays(ui);
        // A page keeps its data when it is left, so it shows again at once.
        if self.destination != destination {
            if push {
                self.history.retain(|route| route != destination);
                self.history.push(self.destination.clone());
            }
            self.destination = destination.into();
            self.filter = 0;
            self.query.clear();
            self.search_open = false;
            ui.global::<Session>().set_search_open(false);
            self.restore_scroll(ui, 0.0);
        }
        self.activate_reads(ui);
        self.refresh_entered(ui);
        self.render(ui);
        if self.pending_route.is_none() {
            self.persist(ui);
        }
    }

    pub(super) fn back(&mut self, ui: &App) -> bool {
        let cancelled_route = self.pending_route.take().is_some();
        let session = ui.global::<Session>();
        if let Some(sheet) = self.sheets.pop() {
            if matches!(sheet, Sheet::Scanner) {
                self.qr_payload = None;
                self.qr_code.clear();
            }
            self.clear_file(ui);
            self.reproject_overlays(ui);
        } else if session.get_drawer() {
            session.set_drawer(false);
        } else if !self.setup.is_empty() {
            let next = match self.setup.as_str() {
                "connecting" if self.setup_method == "qr" => "welcome",
                "connecting" if self.setup_method == "portal" => "portal",
                "connecting" => "credentials",
                "finding-spaces" => "address",
                "credentials" | "portal" => "space",
                "space" if !self.setup_method.is_empty() => self.setup_method.as_str(),
                "welcome" if self.scope.is_none() => return false,
                "welcome" | "success" => "",
                _ => "welcome",
            }
            .to_owned();
            self.setup(ui, &next);
        } else if let Some(draft) = self.draft.take() {
            if let Some(MessageTarget::Reply(thread)) = draft.target {
                self.open_record(ui, "messages", &thread, false);
            } else {
                // Clear the same editor backing values even during a reverse transition.
                self.close_detail(ui, true);
            }
            self.persist(ui);
        } else if self.detail.is_some() {
            self.close_detail(ui, true);
            self.persist(ui);
        } else if self.search_open {
            self.action(ui, "toggle-search", "");
            return true;
        } else if let Some(destination) = self.history.pop() {
            self.navigate(ui, &destination, false);
        } else if self.destination != "home" && self.scope.is_some() {
            self.navigate(ui, "home", false);
        } else {
            return cancelled_route;
        }
        self.activate_reads(ui);
        self.render_status(ui);
        true
    }

    pub(super) fn select(&mut self, ui: &App, index: i32) {
        let index = index.max(0) as usize;
        let previous = (self.day, self.menu_day, self.filter);
        match view::canonical_destination(self.destination.as_str()) {
            "timetable" => self.day = index.min(6),
            "menus" => {
                self.menu_day = index.min(
                    self.data
                        .as_ref()
                        .map_or(0, |data| data.menus.len().saturating_sub(1)),
                )
            }
            "news" | "attendance" => self.filter = index.min(3),
            "homework" | "messages" => self.filter = index.min(2),
            "grades" => self.filter = index.min(1),
            _ => {}
        }
        if previous == (self.day, self.menu_day, self.filter) {
            return;
        }
        self.restore_scroll(ui, 0.0);
        self.render(ui);
        self.persist(ui);
    }

    fn select_date(&mut self, date: NaiveDate) {
        let today = self.today();
        let days = date.signed_duration_since(today).num_days();
        if days.unsigned_abs() <= 130 * 7 {
            self.week =
                ((timetable::monday(date) - timetable::monday(today)).num_days() / 7) as i32;
            self.day = date.weekday().num_days_from_monday() as usize;
        }
    }

    pub(super) fn step(&mut self, ui: &App, offset: i32) {
        if !matches!(
            view::canonical_destination(self.destination.as_str()),
            "timetable" | "agenda" | "lesson-log" | "contents-resources"
        ) {
            return;
        }
        self.week = self.week.saturating_add(offset).clamp(-130, 130);
        self.clear_overlays(ui);
        self.restore_scroll(ui, 0.0);
        self.activate_reads(ui);
        self.render(ui);
        self.persist(ui);
    }

    pub(super) fn current_route(&self) -> Option<SchoolRoute> {
        self.scope.as_ref()?;
        let record = self.detail.as_ref().or_else(|| {
            if let Some(Sheet::Record(record)) = self.sheets.first() {
                Some(record)
            } else {
                None
            }
        });
        Some(
            match (
                view::canonical_destination(self.destination.as_str()),
                record,
            ) {
                (_, Some(record)) if record.kind == "grade" => {
                    SchoolRoute::Grades(Some(record.id.clone()))
                }
                (_, Some(record)) if record.kind == "homework" => {
                    SchoolRoute::Homework(Some(record.id.clone()))
                }
                (_, Some(record)) if record.kind == "lesson" => SchoolRoute::Timetable {
                    lesson: Some(record.id.clone()),
                    date: self
                        .data
                        .as_ref()?
                        .timetable
                        .lessons
                        .iter()
                        .find(|row| row.id == record.id)
                        .map(|row| row.starts.date()),
                },
                ("timetable", _) => SchoolRoute::Timetable {
                    lesson: None,
                    date: None,
                },
                ("homework", _) => SchoolRoute::Homework(None),
                ("grades", _) => SchoolRoute::Grades(None),
                ("skills", _) => SchoolRoute::Skills(record.map(|route| route.id.clone())),
                ("reports", _) => SchoolRoute::Reports(record.map(|route| route.id.clone())),
                ("attendance", _) => SchoolRoute::Attendance(record.map(|route| route.id.clone())),
                ("messages", _) => SchoolRoute::Messages(record.map(|route| route.id.clone())),
                ("news", _) => SchoolRoute::News(record.map(|route| route.id.clone())),
                ("menus", _) => SchoolRoute::Menus,
                ("teachers", _) => SchoolRoute::Teachers,
                ("identity", _) => SchoolRoute::Identity,
                ("settings", _) => SchoolRoute::Settings,
                ("agenda", _) => SchoolRoute::Agenda(record.map(|route| route.id.clone())),
                ("lesson-log", _) => SchoolRoute::LessonLog(record.map(|route| route.id.clone())),
                ("documents", _) => SchoolRoute::Documents(record.map(|route| route.id.clone())),
                ("digital-textbooks", _) => {
                    SchoolRoute::DigitalTextbooks(record.map(|route| route.id.clone()))
                }
                ("contents-resources", _) => {
                    SchoolRoute::ContentsResources(record.map(|route| route.id.clone()))
                }
                ("pedagogical-forums", _) => {
                    SchoolRoute::PedagogicalForums(record.map(|route| route.id.clone()))
                }
                _ => SchoolRoute::Home,
            },
        )
    }

    pub(super) fn receive_intent(&mut self, ui: &App, target: NotificationTarget) {
        if self.mode != Mode::Production {
            return;
        }
        if self.startup.is_some() {
            self.pending_intent = Some(target);
            return;
        }
        if !self.can_open_target(&target) {
            if self.needs_roster(&target.scope.account) {
                let account = target.scope.account.clone();
                let child = target.scope.child.clone();
                self.pending_intent = Some(target);
                self.select_scope(ui, account, Some(child));
            }
            return;
        }
        if self.scope.as_ref() != Some(&target.scope) {
            self.select_scope(ui, target.scope.account, Some(target.scope.child));
        } else {
            self.setup.clear();
            self.setup_ticket = None;
            self.credentials.password = String::new();
            let session = ui.global::<Session>();
            session.set_password(SharedString::default());
            session.set_searching(false);
        }
        if self.scope.is_some() {
            self.pending_route = Some(target.route);
            self.activate_route(ui, 0);
        }
    }

    pub(super) fn can_open_target(&self, target: &NotificationTarget) -> bool {
        let (page, _, _) = route_target(&target.route);
        self.identity_for(&target.scope.account, &target.scope.child)
            .is_some_and(|(_, student)| {
                matches!(page, "home" | "settings") || student.access.tabs.contains(page)
            })
    }

    pub(super) fn activate_route(&mut self, ui: &App, filter: usize) {
        let Some(route) = &self.pending_route else {
            return;
        };
        let (page, _, record) = route_target(route);
        if !self.valid_destination(page) {
            self.pending_route = None;
            return;
        }
        let page = page.to_owned();
        let period = record
            .and_then(|id| match route {
                SchoolRoute::Grades(_) | SchoolRoute::Skills(_) => {
                    id.split_once('/').map(|(period, _)| period)
                }
                SchoolRoute::Reports(_) => Some(id),
                _ => None,
            })
            .map(str::to_owned);
        if let SchoolRoute::Timetable {
            date: Some(date), ..
        } = route
        {
            self.select_date(*date);
        }
        let period_tab = match page.as_str() {
            "grades" => Some(PeriodTab::Grades),
            "skills" => Some(PeriodTab::Skills),
            "reports" => Some(PeriodTab::Reports),
            _ => None,
        };
        if let (Some(period), Some(tab)) = (period.filter(|period| !period.is_empty()), period_tab)
        {
            self.periods.insert(tab, period);
        }
        self.navigate(ui, &page, false);
        self.filter = filter.min(match page.as_str() {
            "grades" => 1,
            "homework" | "messages" => 2,
            "attendance" | "news" => 3,
            _ => 0,
        });
        self.try_route(ui);
        self.render(ui);
    }

    pub(super) fn try_route(&mut self, ui: &App) {
        let Some(route) = &self.pending_route else {
            return;
        };
        let (page, kind, id) = route_target(route);
        if page != self.destination || !self.valid_destination(page) || id.is_none() {
            self.pending_route = None;
            self.persist(ui);
            return;
        }
        let id = id.unwrap_or_default().to_owned();
        if self.open_record(ui, kind, &id, false)
            || !self.priming && self.reads.values().all(|state| state.ticket.is_none())
        {
            self.pending_route = None;
            self.persist(ui);
        }
    }

    pub(super) fn detail_read_key(&self, route: &RecordRoute) -> Option<DetailKey> {
        let key = match route.kind {
            "lesson" => DetailKey::Lesson(route.id.clone()),
            "messages" => DetailKey::Discussion(route.id.clone()),
            "pedagogical-forums" => DetailKey::Forum(route.id.clone()),
            "reports" => DetailKey::Report(route.id.clone()),
            _ => return None,
        };
        (self.scope.as_ref() == Some(&route.scope)
            && self.allowed(record_destination(route.kind))
            && self.provider.reads_detail(key.resource()))
        .then_some(key)
    }

    fn discussion(&self, id: &str) -> Option<&Discussion> {
        if let Some(SchoolResource::Discussion(thread)) =
            self.detail_resources.get(&DetailKey::Discussion(id.into()))
        {
            return Some(thread);
        }
        if let Some(SchoolResource::Discussion(thread)) =
            self.detail_resources.get(&DetailKey::Forum(id.into()))
        {
            return Some(thread);
        }
        self.data
            .as_ref()?
            .discussions
            .iter()
            .find(|row| row.id == id)
    }

    fn record_projection(&self, route: &RecordRoute) -> Option<Detail> {
        if self.scope.as_ref() != Some(&route.scope)
            || !self.allowed(record_destination(route.kind))
        {
            return None;
        }
        let data = self.data.as_ref()?;
        let id = route.id.as_str();
        let key = self.detail_read_key(route);
        let resource = key.as_ref().and_then(|key| self.detail_resources.get(key));
        let mut detail = match route.kind {
            "lesson" => data
                .timetable
                .lessons
                .iter()
                .find(|row| row.id == id)
                .map(|row| {
                    if let Some(SchoolResource::LessonContent(content)) = resource {
                        view::lesson_detail_with_content(
                            row,
                            &data.timetable,
                            &content.content,
                            &content.attachments,
                            &data.homework,
                        )
                    } else {
                        view::lesson_detail(row, &data.timetable, &data.homework)
                    }
                }),
            "homework" => data.homework.iter().find(|row| row.id == id).map(|row| {
                let pending = self.optimistic_homework.get(id);
                let can_write = self.can_write(WriteKind::Homework);
                view::homework_detail(row, pending.copied(), can_write)
            }),
            "assessment" => view::assessment_detail(data, id),
            "grade" => id.split_once('/').and_then(|(period, subject)| {
                let period_grades = data.grades.iter().find(|row| row.period_id == period)?;
                let subject_grades = period_grades
                    .subjects
                    .iter()
                    .find(|row| row.subject.id == subject)?;
                Some(view::grade_detail(
                    subject_grades,
                    period_grades,
                    self.sim_open,
                    &self.sim_score,
                    &self.sim_out_of,
                    &self.sim_weight,
                ))
            }),
            "skills" => {
                let (period, subject) = id.split_once('/')?;
                view::skill_detail(data, period, subject)
            }
            "reports" => {
                let report = match resource {
                    Some(SchoolResource::Report(report)) if report.published => Some(report),
                    Some(SchoolResource::Report(_)) => None,
                    _ => data
                        .reports
                        .iter()
                        .find(|row| row.period_id == id && row.published),
                };
                report.map(|row| {
                    view::report_detail(
                        row,
                        self.period_options(PeriodTab::Reports)
                            .iter()
                            .find(|period| period.id == id),
                        self.files_allowed(),
                    )
                })
            }
            "attendance" => view::attendance_detail(&data.attendance, id),
            "messages" => self.discussion(id).map(|row| {
                view::discussion_detail(
                    row,
                    self.can_write(WriteKind::Send) && self.provider.can_reply(),
                    self.files_allowed(),
                )
            }),
            "news" => data.information.iter().find(|row| row.id == id).map(|row| {
                let pending = self.writes.contains_key(&(
                    route.scope.clone(),
                    WriteKind::Vote,
                    route.id.clone(),
                ));
                view::article(row, self.can_write(WriteKind::Vote), pending)
            }),
            "agenda" => data
                .agenda
                .iter()
                .find(|row| row.id == id)
                .map(view::agenda_detail),
            "lesson-log" => data
                .lesson_log
                .iter()
                .find(|row| row.id == id)
                .map(view::lesson_log_detail),
            "contents-resources" => data
                .contents_resources
                .iter()
                .find(|row| row.id == id)
                .map(view::lesson_log_detail),
            "documents" => data
                .documents
                .iter()
                .find(|row| row.id == id)
                .map(view::school_document),
            "digital-textbooks" => data
                .digital_textbooks
                .iter()
                .find(|row| row.id == id)
                .map(view::school_document),
            "pedagogical-forums" => {
                data.pedagogical_forums
                    .iter()
                    .find(|row| row.id == id)
                    .map(|row| {
                        resource
                            .and_then(|resource| match resource {
                                SchoolResource::Discussion(thread) => {
                                    Some(view::forum_detail(thread, self.files_allowed()))
                                }
                                _ => None,
                            })
                            .unwrap_or_else(|| view::school_document(row))
                    })
            }
            _ => None,
        }?;
        if let Some(state) = key.and_then(|key| self.reads.get(&ReadKey::Detail(key))) {
            detail.loading = state.ticket.is_some();
            if let Some(error) = state.error {
                detail.status = t(error_key(error));
                detail.retry = retryable(error);
                if matches!(error, ProviderError::Forbidden | ProviderError::Unsupported) {
                    detail.rows = Default::default();
                    detail.attachments = Default::default();
                    detail.body = SharedString::default();
                    detail.action = SharedString::default();
                }
            }
        }
        if !self.files_allowed() {
            detail.attachments = Default::default();
        }
        Some(detail)
    }

    pub(super) fn open_record(
        &mut self,
        ui: &App,
        kind: &'static str,
        id: &str,
        mark_read: bool,
    ) -> bool {
        let Some(scope) = self.scope.clone() else {
            return false;
        };
        let route = RecordRoute {
            scope,
            kind,
            id: id.into(),
        };
        let Some(info) = self.record_projection(&route) else {
            return false;
        };
        self.clear_file(ui);
        if matches!(
            kind,
            "reports" | "messages" | "news" | "grade" | "pedagogical-forums"
        ) {
            self.detail_exit.stop();
            self.draft = None;
            self.show_detail(ui, info);
            self.detail = Some(route);
        } else {
            self.sheets.push(Sheet::Record(route));
            self.show_sheet(ui, info);
        }
        self.activate_reads(ui);
        self.reproject_overlays(ui);
        if mark_read {
            let mutation = match kind {
                "messages"
                    if self.data.as_ref().is_some_and(|data| {
                        data.discussions
                            .iter()
                            .any(|row| row.id == id && row.unread > 0)
                    }) =>
                {
                    Some(Mutation::ReadThread { id: id.into() })
                }
                "news"
                    // A survey is acknowledged by its answer, with a form of
                    // the interface or without: the repository refuses to
                    // mark one read on its own.
                    if self.data.as_ref().is_some_and(|data| {
                        data.information
                            .iter()
                            .any(|row| row.id == id && !row.read && !row.is_survey)
                    }) =>
                {
                    Some(Mutation::ReadNews { id: id.into() })
                }
                _ => None,
            };
            if let Some(mutation) = mutation {
                self.submit_write(ui, mutation);
            }
            self.persist(ui);
        }
        true
    }

    fn show_detail(&self, ui: &App, info: Detail) {
        let session = ui.global::<Session>();
        session.set_retained_detail_page(info.kind);
        session.set_detail_page(info.kind);
        session.set_detail(info);
    }

    fn show_sheet(&self, ui: &App, info: Detail) {
        let session = ui.global::<Session>();
        if info.kind == DetailKind::None {
            if !session.get_sheet_open() {
                return;
            }
            session.set_sheet_open(false);
            if self.appearance.reduce_motion() {
                session.set_sheet(Detail::default());
            } else {
                let weak = ui.as_weak();
                self.sheet_exit.start(
                    TimerMode::SingleShot,
                    Duration::from_millis(250),
                    move || {
                        if let Some(ui) = weak.upgrade() {
                            let session = ui.global::<Session>();
                            if !session.get_sheet_open() {
                                session.set_sheet(Detail::default());
                                session.set_sheet_origin(Default::default());
                            }
                        }
                    },
                );
            }
            return;
        }
        self.sheet_exit.stop();
        if !session.get_sheet_open() {
            session.set_sheet_origin(session.get_action_origin());
        }
        session.set_sheet(info);
        session.set_sheet_open(true);
    }

    fn push_sheet(&mut self, ui: &App, route: Sheet) {
        self.clear_file(ui);
        self.sheets.push(route);
        self.reproject_overlays(ui);
    }

    pub(super) fn reproject_overlays(&mut self, ui: &App) {
        if let Some(detail) = self.detail.as_ref().filter(|_| self.draft.is_none()) {
            if let Some(info) = self.record_projection(detail) {
                self.show_detail(ui, info);
            } else {
                self.close_detail(ui, false);
            }
        }
        let sheet = self.sheets.last().and_then(|route| match route {
            Sheet::Account => Some(view::accounts(self, self.account_management)),
            Sheet::Picker(key) => view::settings_detail(self, key),
            Sheet::Record(route) => self.record_projection(route),
            Sheet::Document(url) => self
                .data
                .as_ref()
                .and_then(|data| view::document(data, url)),
            Sheet::Recipient => Some(self.recipient_picker()),
            Sheet::Scanner => Some(view::detail(DetailKind::Scanner, "qr", t("setup-qr"))),
            Sheet::RemoveAccount => Some(Detail {
                body: t("confirm-remove-account"),
                action: t("remove-account"),
                ..view::detail(DetailKind::RemoveAccount, "bin", t("remove-account"))
            }),
        });
        if sheet.is_none() && matches!(self.sheets.last(), Some(Sheet::Record(_))) {
            self.sheets.pop();
            self.clear_file(ui);
            self.activate_reads(ui);
            self.reproject_overlays(ui);
            return;
        }
        self.show_sheet(ui, sheet.unwrap_or_default());
        let session = ui.global::<Session>();
        session.set_sending(self.scope.as_ref().is_some_and(|scope| {
            self.writes
                .contains_key(&(scope.clone(), WriteKind::Send, String::new()))
        }));
        session.set_send_uncertain(
            self.scope
                .as_ref()
                .is_some_and(|scope| self.uncertain_sends.contains(scope)),
        );
    }

    fn toggle_homework(&mut self, ui: &App, id: &str) {
        let Some(row) = self
            .data
            .as_ref()
            .and_then(|data| data.homework.iter().find(|row| row.id == id))
        else {
            return;
        };
        // The provider refuses an assignment the school takes no change for.
        if !row.manual_switch {
            return;
        }
        let mutation = Mutation::Homework {
            id: id.into(),
            done: !row.done,
        };
        self.submit_write(ui, mutation);
    }

    fn submit_write(&mut self, ui: &App, mutation: Mutation) {
        let Some(scope) = self.scope.clone() else {
            return;
        };
        let (kind, record, done) = match &mutation {
            Mutation::Homework { id, done } => (WriteKind::Homework, id.clone(), Some(*done)),
            Mutation::ReadThread { id } => (WriteKind::ReadThread, id.clone(), None),
            Mutation::ReadNews { id } => (WriteKind::ReadNews, id.clone(), None),
            Mutation::Vote { id, .. } => (WriteKind::Vote, id.clone(), None),
            Mutation::Send { .. } => (WriteKind::Send, String::new(), None),
        };
        let key = (scope.clone(), kind, record.clone());
        if !self.can_write(kind)
            || self.writes.contains_key(&key)
            || (kind == WriteKind::Send && self.uncertain_sends.contains(&scope))
        {
            return;
        }
        if let Some(done) = done {
            self.optimistic_homework.insert(record.clone(), done);
        }
        let provider = self.provider.clone();
        let epoch = self.scope_epoch;
        let worker_scope = scope.clone();
        let receipt = WriteReceipt { kind, record, done };
        let id = self.worker.detached(
            ui,
            async move { provider.write(worker_scope, mutation).await },
            move |id, result| Response::Write(epoch, id, scope, receipt, result),
        );
        if kind == WriteKind::Homework {
            view::update_homework(ui, self, &key.2);
        }
        self.writes.insert(key, id);
        self.reproject_overlays(ui);
    }

    pub(super) fn write_finished(
        &mut self,
        ui: &App,
        epoch: u64,
        id: u64,
        scope: Scope,
        receipt: WriteReceipt,
        result: Result<WriteOutcome, ProviderError>,
    ) {
        let key = (scope.clone(), receipt.kind, receipt.record.clone());
        if self.writes.get(&key) != Some(&id) {
            return;
        }
        self.writes.remove(&key);
        let result = match result {
            Ok(result) => result,
            // Losing the terminal response says nothing about whether the server wrote it.
            Err(ProviderError::TaskFailed | ProviderError::Timeout | ProviderError::Offline) => {
                WriteOutcome::Uncertain
            }
            Err(error) => WriteOutcome::Failed(error),
        };
        if receipt.kind == WriteKind::Send && matches!(result, WriteOutcome::Uncertain) {
            self.uncertain_sends.insert(scope.clone());
        }
        if self.scope.as_ref() != Some(&scope) {
            return;
        }
        if epoch != self.scope_epoch {
            self.reconcile_write(ui, receipt.kind);
            self.reproject_overlays(ui);
            return;
        }
        if receipt.kind == WriteKind::Homework {
            self.optimistic_homework.remove(&receipt.record);
        }
        let cache_failed = matches!(result, WriteOutcome::CommittedCacheFailed { .. });
        match result {
            WriteOutcome::Committed { thread } | WriteOutcome::CommittedCacheFailed { thread } => {
                let was_composing = receipt.kind == WriteKind::Send && self.draft.is_some();
                if let Some(done) = receipt.done {
                    if let Some(row) = self.data.as_mut().and_then(|data| {
                        data.homework
                            .iter_mut()
                            .find(|row| row.id == receipt.record)
                    }) {
                        row.done = done;
                    }
                }
                if was_composing {
                    self.navigate(ui, "messages", true);
                    if let Some(thread) = thread {
                        self.pending_route = Some(SchoolRoute::Messages(Some(thread)));
                    }
                }
                self.snack(
                    ui,
                    if cache_failed {
                        "write-cache-failed"
                    } else {
                        match receipt.kind {
                            WriteKind::Homework if receipt.done == Some(true) => "homework-done",
                            WriteKind::Homework => "homework-undone",
                            WriteKind::Vote => "vote-saved",
                            WriteKind::Send => "message-sent",
                            WriteKind::ReadThread | WriteKind::ReadNews => "marked-read",
                        }
                    },
                );
                self.reconcile_write(ui, receipt.kind);
            }
            WriteOutcome::Failed(error) => {
                if receipt.kind == WriteKind::Send && self.draft.is_some() {
                    self.compose_error = Some(error_key(error));
                } else {
                    self.snack(ui, error_key(error));
                }
            }
            WriteOutcome::Uncertain => {
                if receipt.kind == WriteKind::Send && self.draft.is_some() {
                    self.compose_error = Some("send-uncertain");
                } else {
                    self.snack(ui, "write-uncertain");
                }
                self.reconcile_write(ui, receipt.kind);
            }
        }
        self.render(ui);
        self.reproject_overlays(ui);
    }

    fn reconcile_write(&mut self, ui: &App, kind: WriteKind) {
        for key in self.requested().into_iter().filter(|key| {
            matches!(
                (kind, key),
                (WriteKind::Homework, ReadKey::Homework { .. })
                    | (WriteKind::Send | WriteKind::ReadThread, ReadKey::Messages)
                    | (
                        WriteKind::Send | WriteKind::ReadThread,
                        ReadKey::Detail(DetailKey::Discussion(_))
                    )
                    | (WriteKind::Vote | WriteKind::ReadNews, ReadKey::News)
            )
        }) {
            self.start_read(ui, key, ReadMode::Force);
        }
    }

    pub(super) fn compose(&mut self, ui: &App, recipient: &str, reply: bool) {
        let session = ui.global::<Session>();
        if !self.can_write(WriteKind::Send)
            || reply && !self.provider.can_reply()
            || self.draft.is_some()
            || session.get_sending()
        {
            return;
        }
        let draft = if reply {
            let Some(thread) = self
                .detail
                .as_ref()
                .filter(|route| route.kind == "messages")
                .and_then(|route| self.discussion(&route.id))
                .filter(|thread| !thread.closed && !session.get_detail().action.is_empty())
            else {
                return;
            };
            Draft {
                target: Some(MessageTarget::Reply(thread.id.clone())),
                recipient: thread.correspondent.clone(),
                subject: thread.subject.clone(),
                ..Draft::default()
            }
        } else if recipient.is_empty() {
            Draft::default()
        } else {
            let Some(teacher) = self.data.as_ref().and_then(|data| {
                data.teachers
                    .iter()
                    .find(|row| row.id == recipient && row.can_message)
            }) else {
                return;
            };
            Draft {
                target: Some(MessageTarget::Recipient(teacher.id.clone())),
                recipient: teacher.name.clone(),
                ..Draft::default()
            }
        };
        self.detail_exit.stop();
        self.compose_error = None;
        self.draft = Some(draft);
        self.sync_draft(ui);
        self.show_detail(
            ui,
            Detail {
                kind: DetailKind::Compose,
                ..Detail::default()
            },
        );
        self.activate_reads(ui);
        self.reproject_overlays(ui);
        if !reply && recipient.is_empty() && self.mode != Mode::Preview {
            self.start_recipient_read(ui);
        }
    }

    fn start_recipient_read(&mut self, ui: &App) {
        if self.allowed("teachers") && !self.reads.contains_key(&ReadKey::Teachers) {
            self.start_read(ui, ReadKey::Teachers, ReadMode::CacheOnly);
        }
    }

    fn sync_draft(&self, ui: &App) {
        let Some(draft) = &self.draft else { return };
        let session = ui.global::<Session>();
        session.set_replying(matches!(draft.target, Some(MessageTarget::Reply(_))));
        session.set_recipient(draft.recipient.as_str().into());
        session.set_subject(draft.subject.as_str().into());
        session.set_message(draft.body.as_str().into());
        session.set_compose_error(self.compose_error.map(t).unwrap_or_default());
    }

    fn recipient_picker(&self) -> Detail {
        let rows = self
            .data
            .iter()
            .flat_map(|data| data.teachers.iter())
            .filter(|row| row.can_message)
            .map(|teacher| {
                view::entry(
                    &format!("recipient/{}", teacher.id),
                    "person",
                    &teacher.name,
                    teacher.subjects.first().map_or("", |row| &row.name),
                )
            });
        Detail {
            rows: view::list(rows),
            summary: if self
                .reads
                .get(&ReadKey::Teachers)
                .is_some_and(|state| state.ticket.is_some())
            {
                t("refreshing")
            } else {
                SharedString::default()
            },
            ..view::detail(DetailKind::Picker, "people", t("choose-recipient"))
        }
    }

    fn send_message(&mut self, ui: &App) {
        let Some(draft) = &self.draft else { return };
        if self
            .scope
            .as_ref()
            .is_some_and(|scope| self.uncertain_sends.contains(scope))
        {
            self.compose_error = Some("send-uncertain");
            self.sync_draft(ui);
            return;
        }
        // A reply carries no subject of its own: it answers the message the
        // discussion names, and the repository sends no subject with it.
        let Some(target) = draft.target.clone().filter(|target| {
            !draft.body.trim().is_empty()
                && (matches!(target, MessageTarget::Reply(_)) || !draft.subject.trim().is_empty())
        }) else {
            self.compose_error = Some("compose-required");
            self.sync_draft(ui);
            return;
        };
        let valid_target = match &target {
            MessageTarget::Recipient(id) => self.data.as_ref().is_some_and(|data| {
                data.teachers
                    .iter()
                    .any(|row| row.id == *id && row.can_message)
            }),
            MessageTarget::Reply(id) => {
                self.discussion(id).is_some_and(|row| !row.closed)
                    && !self
                        .reads
                        .get(&ReadKey::Detail(DetailKey::Discussion(id.clone())))
                        .and_then(|state| state.error)
                        .is_some_and(|error| {
                            matches!(error, ProviderError::Forbidden | ProviderError::Unsupported)
                        })
            }
        };
        if !self.can_write(WriteKind::Send) || !valid_target {
            self.compose_error = Some("access-denied");
            self.sync_draft(ui);
            return;
        }
        let mutation = Mutation::Send {
            target,
            subject: draft.subject.clone(),
            body: draft.body.clone(),
        };
        self.compose_error = None;
        self.sync_draft(ui);
        self.submit_write(ui, mutation);
    }

    /// Brings the snackbar up with the line of `key`. The text is set at
    /// once; a snackbar that is not up yet is shown on the next turn of the
    /// event loop, so that it rises from the bar instead of standing there.
    pub(super) fn snack(&mut self, ui: &App, key: &'static str) {
        self.snackbar_id = Some(key);
        let session = ui.global::<Session>();
        self.snackbar_exit.stop();
        session.set_snackbar(t(key));
        session.set_snackbar_retry(false);
        self.arm_snackbar(ui);
        if !session.get_snackbar_shown() {
            let weak = ui.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    let session = ui.global::<Session>();
                    // Sent down again on the turn it was raised.
                    if !session.get_snackbar().is_empty() {
                        session.set_snackbar_shown(true);
                    }
                }
            });
        }
    }

    /// Sends the snackbar down. Its text goes once the way down has ended,
    /// at once where the system asks for no motion.
    pub(super) fn hide_snackbar(&mut self, ui: &App) {
        self.snackbar_id = None;
        self.snackbar.stop();
        let session = ui.global::<Session>();
        session.set_snackbar_retry(false);
        if !session.get_snackbar_shown() {
            session.set_snackbar(SharedString::default());
            return;
        }
        session.set_snackbar_shown(false);
        let exit = if self.appearance.reduce_motion() {
            Duration::ZERO
        } else {
            SNACKBAR_EXIT
        };
        let weak = ui.as_weak();
        self.snackbar_exit
            .start(TimerMode::SingleShot, exit, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Session>().set_snackbar(SharedString::default());
                }
            });
    }

    /// Starts the time a visible snackbar stays, counted from now.
    pub(super) fn arm_snackbar(&mut self, ui: &App) {
        let weak = ui.as_weak();
        self.snackbar
            .start(TimerMode::SingleShot, self.snackbar_timeout, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Backend>()
                        .invoke_action("dismiss".into(), SharedString::default());
                }
            });
    }

    fn search_schools(&self, ui: &App) {
        let query = self.school_query.to_lowercase();
        ui.global::<Session>().set_establishments(view::list(
            self.establishments
                .iter()
                .filter(|(_, key)| key.contains(&query))
                .map(|(school, _)| {
                    view::entry(
                        &school.url,
                        "school",
                        &school.name,
                        strings::args(
                            "school-distance",
                            &[
                                ("town", &school.town),
                                ("distance", &strings::number(school.distance_km, 1)),
                            ],
                        ),
                    )
                }),
        ));
    }

    pub(super) fn set_establishments(&mut self, ui: &App, schools: Vec<Establishment>) {
        self.establishments = schools
            .into_iter()
            .map(|school| {
                let index = format!("{} {}", school.name, school.town).to_lowercase();
                (school, index)
            })
            .collect();
        self.search_schools(ui);
    }

    pub(super) fn discovery_finished(
        &mut self,
        ui: &App,
        id: u64,
        result: Result<Resource<Vec<Establishment>>, ProviderError>,
    ) {
        if self.setup != "search" || !worker::matches(&self.setup_ticket, id) {
            return;
        }
        self.setup_ticket = None;
        ui.global::<Session>().set_searching(false);
        match result {
            Ok(result) => self.set_establishments(ui, result.data),
            Err(error) => self.setup_error = Some(error_key(error)),
        }
        self.render(ui);
    }

    pub(super) fn setup(&mut self, ui: &App, destination: &str) {
        if destination == "demo" {
            self.enter_demo(ui);
            return;
        }
        let supported = match destination {
            "qr" => self.mode != Mode::Production || self.provider.can_scan(),
            "search" => self.provider.can_discover(),
            "address" | "space" | "credentials" | "success" => {
                self.provider.can_connect() || self.mode == Mode::Preview
            }
            "portal" => self.provider.can_connect_portal() || self.mode == Mode::Preview,
            "welcome" | "finish" | "" => true,
            _ => false,
        };
        if !supported {
            return;
        }
        self.setup_error = None;
        self.setup_notice = None;
        self.setup_ticket = None;
        let session = ui.global::<Session>();
        session.set_searching(false);
        session.set_password(SharedString::default());
        self.credentials.password = String::new();
        self.clear_overlays(ui);
        match destination {
            "qr" => {
                self.qr_code.clear();
                self.qr_payload = None;
                if self.mode == Mode::Production {
                    self.scan_generation = self.scan_generation.wrapping_add(1);
                    let generation = self.scan_generation;
                    let weak = ui.as_weak();
                    self.services.scan_qr_code(Box::new(move |result| {
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = weak.upgrade() {
                                ui.global::<Backend>()
                                    .invoke_scanned(generation, result.unwrap_or_default().into());
                            }
                        });
                    }));
                } else {
                    self.push_sheet(ui, Sheet::Scanner);
                }
                return;
            }
            "search" => {
                self.school_query.clear();
                self.establishments.clear();
                self.search_schools(ui);
                session.set_searching(true);
                let provider = self.provider.clone();
                self.setup_ticket = Some(self.worker.start(
                    ui,
                    async move { provider.establishments().await },
                    Response::Establishments,
                ));
            }
            "welcome" => {
                self.credentials = Credentials::default();
                self.setup_method.clear();
                self.school_query.clear();
            }
            "finish" | "" => {
                self.setup.clear();
                if self.scope.is_none() {
                    if self.account_info().is_some() {
                        self.push_sheet(ui, Sheet::Account);
                    } else {
                        self.setup = "welcome".into();
                    }
                }
                self.render(ui);
                return;
            }
            "space" => self.credentials.username.clear(),
            _ => {}
        }
        self.setup = destination.into();
        self.render(ui);
    }

    pub(super) fn scanned(&mut self, ui: &App, generation: i32, payload: SharedString) {
        if self.scan_generation != generation || self.setup != "welcome" {
            return;
        }
        if payload.is_empty() || payload.len() > 8192 {
            self.snack(ui, "qr-scan-failed");
            return;
        }
        self.qr_payload = Some(payload.to_string());
        self.credentials.remember = true;
        self.render(ui);
        self.push_sheet(ui, Sheet::Scanner);
    }

    fn discover_spaces(&mut self, ui: &App) {
        if self.mode != Mode::Production {
            self.setup(ui, "space");
            return;
        }
        self.setup = "finding-spaces".into();
        self.setup_error = None;
        let provider = self.provider.clone();
        let address = self.credentials.address.clone();
        self.setup_ticket = Some(self.worker.start(
            ui,
            async move { provider.login_spaces(address).await },
            Response::LoginSpaces,
        ));
    }

    pub(super) fn spaces_finished(
        &mut self,
        ui: &App,
        id: u64,
        result: Result<SignInSpaces, ProviderError>,
    ) {
        if self.setup != "finding-spaces" || !worker::matches(&self.setup_ticket, id) {
            return;
        }
        self.setup_ticket = None;
        match result {
            Ok(spaces) => {
                self.spaces = spaces.direct;
                self.portal_spaces = spaces.delegated;
                // A delegated space is a way in only where the platform can
                // open the portal.
                let portal = self.mode != Mode::Production || self.provider.can_connect_portal();
                if !self.spaces.is_empty() || portal && !self.portal_spaces.is_empty() {
                    self.setup(ui, "space");
                } else {
                    self.setup = "address".into();
                    self.setup_error = Some("delegated-sign-in");
                }
            }
            Err(error) => {
                self.setup = "address".into();
                self.setup_error = Some(error_key(error));
            }
        }
        self.render(ui);
    }

    /// Opens the school portal for the space chosen at the address. The
    /// platform runs the sign-in and names its outcome; the provider then
    /// signs in with what the portal handed over.
    fn connect_portal(&mut self, ui: &App) {
        if self.setup != "portal"
            || (self.mode == Mode::Production && !self.provider.can_connect_portal())
        {
            return;
        }
        let Some(address) = school_address(&self.credentials.address) else {
            self.setup_error = Some("invalid-address");
            return;
        };
        self.setup = "connecting".into();
        self.setup_error = None;
        self.setup_notice = None;
        let provider = self.provider.clone();
        let parent = self.credentials.parent;
        let remember = self.credentials.remember;
        self.start_sign_in(ui, self.provider.portal_time(), remember, async move {
            provider.connect_portal(address, parent, remember).await
        });
    }

    fn connect_qr(&mut self, ui: &App) {
        if !matches!(self.sheets.last(), Some(Sheet::Scanner)) {
            return;
        }
        if self.qr_code.len() != 4 || !self.qr_code.bytes().all(|byte| byte.is_ascii_digit()) {
            self.setup_error = Some("invalid-code");
            return;
        }
        if self.mode != Mode::Production {
            self.credentials.address = "https://jean-moulin.example/pronote/".into();
            self.setup_method = "welcome".into();
            self.setup(ui, "space");
            return;
        }
        let Some(payload) = self.qr_payload.clone() else {
            return;
        };
        let provider = self.provider.clone();
        let pin = std::mem::take(&mut self.qr_code);
        let remember = self.credentials.remember;
        self.setup_method = "qr".into();
        self.setup = "connecting".into();
        self.setup_error = None;
        self.clear_overlays(ui);
        self.start_sign_in(ui, self.provider.sign_in_time(), remember, async move {
            provider.connect_qr(payload, pin, remember).await
        });
    }

    fn connect(&mut self, ui: &App) {
        if self.setup != "credentials" || !self.provider.can_connect() {
            return;
        }
        if self.credentials.username.trim().is_empty() || self.credentials.password.is_empty() {
            self.setup_error = Some("wrong-credentials");
            return;
        }
        let Some(address) = school_address(&self.credentials.address) else {
            self.setup_error = Some("invalid-address");
            return;
        };
        let session = ui.global::<Session>();
        self.setup = "connecting".into();
        self.setup_error = None;
        let credentials = Credentials {
            address,
            username: self.credentials.username.clone(),
            password: std::mem::take(&mut self.credentials.password),
            parent: self.credentials.parent,
            remember: self.credentials.remember,
        };
        session.set_password(SharedString::default());
        let provider = self.provider.clone();
        self.start_sign_in(
            ui,
            self.provider.sign_in_time(),
            credentials.remember,
            async move { provider.connect(credentials).await },
        );
    }

    /// Starts a sign-in and keeps whether it asked to remember its account,
    /// for the reply when nobody waits for the sign-in any more. The watch
    /// of the interface ends after `limit`: the sign-in goes on.
    fn start_sign_in(
        &mut self,
        ui: &App,
        limit: Duration,
        remembered: bool,
        work: impl std::future::Future<Output = Result<Resource<ClientInfo>, ProviderError>>
            + Send
            + 'static,
    ) {
        let ticket = self.worker.sign_in(ui, work);
        self.sign_ins.push((ticket.id(), remembered));
        self.setup_ticket = Some(ticket);
        let weak = ui.as_weak();
        self.sign_in_watch
            .start(TimerMode::SingleShot, limit, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Backend>().invoke_sign_in_time_out();
                }
            });
    }

    /// The sign-in in flight is past the time the interface gives it.
    pub(super) fn sign_in_time_out(&mut self, ui: &App) {
        self.sign_in_watch.stop();
        let Some(id) = self.setup_ticket.as_ref().map(worker::Ticket::id) else {
            return;
        };
        self.sign_in_timed_out(ui, id);
    }

    /// The provider removed an account. The list follows, and the scope
    /// goes to another account or to the welcome screen when none is left.
    pub(super) fn account_removed(
        &mut self,
        ui: &App,
        id: String,
        result: Result<(), ProviderError>,
    ) {
        match result {
            Ok(()) => {
                self.roster.retain(|row| row.id != id);
                self.temporary_account.take_if(|temporary| *temporary == id);
                if self.default_account == id {
                    self.default_account.clear();
                }
                if self.account == id {
                    let next = self
                        .roster
                        .first()
                        .map_or_else(String::new, |row| row.id.clone());
                    self.select_scope(ui, next, None);
                }
                self.snack(ui, "account-removed");
                self.persist(ui);
            }
            Err(error) => self.snack(ui, error_key(error)),
        }
        self.render(ui);
        self.reproject_overlays(ui);
    }

    pub(super) fn connection_finished(
        &mut self,
        ui: &App,
        id: u64,
        result: Result<Resource<ClientInfo>, ProviderError>,
    ) {
        if self.setup != "connecting" || !worker::matches(&self.setup_ticket, id) {
            return self.late_connection(ui, id, result);
        }
        self.sign_in_watch.stop();
        self.sign_ins.retain(|(waiting, _)| *waiting != id);
        self.setup_ticket = None;
        match result {
            Ok(result) => {
                let id = result.data.id.clone();
                self.roster.retain(|row| row.id != id);
                self.roster.push(result.data);
                self.select_scope(ui, id.clone(), None);
                self.temporary_account = (!self.credentials.remember).then_some(id);
                self.qr_payload = None;
                if self.scope.is_some() {
                    self.setup = "success".into();
                }
                self.persist(ui);
            }
            Err(error) => self.sign_in_failed(ui, error),
        }
        self.render(ui);
    }

    /// A sign-in is past the time the interface gives it. Its work goes on:
    /// its screen reports a timeout and stops waiting, and the outcome
    /// arrives as the reply of a sign-in nobody waits for.
    fn sign_in_timed_out(&mut self, ui: &App, id: u64) {
        if self.setup != "connecting" || !worker::matches(&self.setup_ticket, id) {
            return;
        }
        self.setup_ticket = None;
        self.sign_in_failed(ui, ProviderError::Timeout);
        self.render(ui);
    }

    /// The reply of a sign-in nobody waits for: the user left its screen, or
    /// the interface reported a timeout and the sign-in ended after it. A
    /// success of a sign-in that asked to remember the account stands, since
    /// the account is saved: the list takes it and nothing else moves. A
    /// failure reports to nobody, and a session the user chose not to keep
    /// leaves with the screen they left.
    fn late_connection(
        &mut self,
        ui: &App,
        id: u64,
        result: Result<Resource<ClientInfo>, ProviderError>,
    ) {
        let kept = self
            .sign_ins
            .iter()
            .find(|(waiting, _)| *waiting == id)
            .map(|(_, remembered)| *remembered);
        self.sign_ins.retain(|(waiting, _)| *waiting != id);
        let (Some(true), Ok(result)) = (kept, result) else {
            return;
        };
        let id = result.data.id.clone();
        let first = self.roster.is_empty();
        self.roster.retain(|row| row.id != id);
        self.roster.push(result.data);
        // The screen of that sign-in takes back the timeout it reported.
        if self.setup_error == Some(error_key(ProviderError::Timeout))
            && self.setup_ticket.is_none()
        {
            self.setup_error = None;
        }
        // The welcome screen is for an installation without an account. With
        // one saved now, the picker of accounts opens, as it does at start.
        if first && self.scope.is_none() && self.setup == "welcome" && self.sheets.is_empty() {
            self.setup.clear();
            self.sheets.push(Sheet::Account);
        }
        self.render(ui);
        self.reproject_overlays(ui);
    }

    /// Shows on the screen of a sign-in how it failed with `error`.
    fn sign_in_failed(&mut self, ui: &App, error: ProviderError) {
        if self.setup_method == "qr" {
            self.setup_error = Some(error_key(error));
            self.setup = "welcome".into();
            self.push_sheet(ui, Sheet::Scanner);
        } else if self.setup_method == "portal" {
            // A portal closed before it signed in is the user's choice, not
            // an error; the portal opens again from here.
            if error == ProviderError::PortalCancelled {
                self.setup_notice = Some("portal-cancelled");
                self.setup_error = None;
            } else {
                self.setup_notice = None;
                self.setup_error = Some(error_key(error));
            }
            self.setup = "portal".into();
        } else {
            self.setup_error = Some(error_key(error));
            self.setup = "credentials".into();
        }
    }

    pub(super) fn edit(&mut self, ui: &App, key: &str, value: &str) {
        let session = ui.global::<Session>();
        match key {
            "query"
                if matches!(
                    view::canonical_destination(self.destination.as_str()),
                    "messages"
                        | "homework"
                        | "lesson-log"
                        | "documents"
                        | "grades"
                        | "skills"
                        | "reports"
                        | "attendance"
                        | "news"
                        | "menus"
                        | "teachers"
                        | "agenda"
                        | "digital-textbooks"
                        | "pedagogical-forums"
                        | "contents-resources"
                ) =>
            {
                self.restore_scroll(ui, 0.0);
                self.query = value.into();
                session.set_query(value.into());
                if let Some(data) = &self.data {
                    view::page(ui, self, data);
                }
            }
            "school-query" if self.setup == "search" => {
                self.school_query = value.into();
                session.set_school_query(value.into());
                self.search_schools(ui);
            }
            "username" => {
                self.credentials.username = value.into();
                session.set_username(value.into());
            }
            "password" if self.setup == "credentials" => {
                self.credentials.password = value.into();
                session.set_password(value.into());
            }
            "remember" => {
                self.credentials.remember = value == "yes";
                session.set_remember(self.credentials.remember);
            }
            "address" => {
                self.credentials.address = value.into();
                session.set_address(value.into());
            }
            "qr-code" => self.qr_code = value.into(),
            "sim-score" => {
                self.sim_score = value.into();
                self.reproject_overlays(ui);
            }
            "sim-out-of" => {
                self.sim_out_of = value.into();
                self.reproject_overlays(ui);
            }
            "sim-weight" => {
                self.sim_weight = value.into();
                self.reproject_overlays(ui);
            }
            "subject" | "message" => {
                if let Some(draft) = &mut self.draft {
                    if key == "subject" && !matches!(draft.target, Some(MessageTarget::Reply(_))) {
                        draft.subject = value.into();
                    } else if key == "message" {
                        draft.body = value.into();
                    }
                    self.sync_draft(ui);
                }
            }
            _ => {}
        }
    }

    fn settings(&mut self, ui: &App, id: &str) {
        match id {
            "accounts" => {
                self.account_management = true;
                self.push_sheet(ui, Sheet::Account);
            }
            "motion" => self.appearance.reduced = !self.appearance.reduced,
            key if view::settings_detail(self, key).is_some() => {
                self.push_sheet(ui, Sheet::Picker(key.into()))
            }
            _ => return,
        }
        self.apply_appearance(ui);
        self.persist(ui);
    }

    fn detail_row(&mut self, ui: &App, id: &str) {
        if let Some(value) = id.strip_prefix("copy-text:") {
            ui.invoke_copy_link(value.into());
            self.snack(ui, "copied");
            return;
        }
        if let Some(destination) = id.strip_prefix("navigation/") {
            let canonical = view::canonical_destination(destination);
            if view::HIDEABLE_DESTINATIONS.contains(&destination)
                && self
                    .identity()
                    .is_some_and(|(_, student)| student.access.tabs.contains(canonical))
            {
                if !self.hidden_destinations.remove(destination) {
                    self.hidden_destinations.insert(destination.into());
                }
                self.persist(ui);
                self.render(ui);
                self.reproject_overlays(ui);
            }
            return;
        }
        if id.starts_with("assessment/")
            && self
                .detail
                .as_ref()
                .is_some_and(|route| route.kind == "grade")
        {
            self.open_record(ui, "assessment", id, false);
            return;
        }
        if id.starts_with("https://") || id.starts_with("attachment/") {
            self.open_link(ui, id);
            return;
        }
        if let Some(option) = id
            .strip_prefix("vote-")
            .and_then(|text| text.parse::<usize>().ok())
        {
            if let Some(route) = self.detail.as_ref().filter(|route| route.kind == "news") {
                if self.data.as_ref().is_some_and(|data| {
                    data.information.iter().any(|row| {
                        row.id == route.id
                            && row
                                .survey
                                .as_ref()
                                .is_some_and(|survey| option < survey.options.len())
                    })
                }) {
                    self.submit_write(
                        ui,
                        Mutation::Vote {
                            id: route.id.clone(),
                            option,
                        },
                    );
                }
            }
            return;
        }
        if matches!(self.sheets.last(), Some(Sheet::Account)) {
            match id {
                "default-account" if self.mode != Mode::Production => {
                    self.default_account.clone_from(&self.account)
                }
                "remove-account" => {
                    self.push_sheet(ui, Sheet::RemoveAccount);
                    return;
                }
                _ => {}
            }
        }
        let Some((kind, value)) = id.split_once('/') else {
            return;
        };
        match kind {
            "homework" => {
                self.open_record(ui, "homework", value, true);
                return;
            }
            "account"
                if matches!(self.sheets.last(), Some(Sheet::Account))
                    && self.roster.iter().any(|row| row.id == value) =>
            {
                if self.account == value && self.scope.is_some() {
                    return;
                }
                self.select_scope(
                    ui,
                    value.into(),
                    self.remembered_children.get(value).cloned(),
                );
                if self.scope.is_some() {
                    self.sheets.push(Sheet::Account);
                }
            }
            "child"
                if matches!(self.sheets.last(), Some(Sheet::Account))
                    && self.account_info().is_some_and(|account| {
                        account
                            .children
                            .iter()
                            .filter(|row| row.id == value)
                            .count()
                            == 1
                    }) =>
            {
                if self.child != value {
                    self.select_scope(ui, self.account.clone(), Some(value.into()));
                }
            }
            "recipient" if matches!(self.sheets.last(), Some(Sheet::Recipient)) => {
                if let Some(teacher) = self.data.as_ref().and_then(|data| {
                    data.teachers
                        .iter()
                        .find(|row| row.id == value && row.can_message)
                }) {
                    if let Some(draft) = &mut self.draft {
                        draft.target = Some(MessageTarget::Recipient(teacher.id.clone()));
                        draft.recipient.clone_from(&teacher.name);
                    }
                }
                self.sheets.pop();
                self.sync_draft(ui);
            }
            "theme" => {
                if let Some(mode) = ["system", "light", "dark"]
                    .iter()
                    .position(|key| *key == value)
                {
                    self.appearance.mode = mode;
                    self.apply_appearance(ui);
                }
            }
            "seed" => {
                self.appearance.seed =
                    ["seed-blue", "seed-green", "seed-purple", "seed-terracotta"]
                        .iter()
                        .position(|key| *key == value);
                self.apply_appearance(ui);
            }
            "sync-interval" if matches!(self.sheets.last(), Some(Sheet::Picker(key)) if key == "sync-interval") =>
            {
                self.sync_minutes = ["15", "30", "60", "180", "1440"]
                    .contains(&value)
                    .then(|| value.parse().expect("listed interval"));
            }
            "notification" if matches!(self.sheets.last(), Some(Sheet::Picker(key)) if key == "notification-categories") => {
                if NOTIFICATION_CATEGORIES.iter().any(|(id, _)| *id == value) {
                    let categories = self.notifications.get_or_insert_with(|| {
                        NOTIFICATION_CATEGORIES
                            .iter()
                            .map(|(id, _)| (*id).into())
                            .collect()
                    });
                    if !categories.remove(value) {
                        categories.insert(value.into());
                    }
                }
            }
            "language" => {
                self.apply_locale(ui, value);
                if self.setup == "search" {
                    self.search_schools(ui);
                }
                if let Some(key) = self.snackbar_id {
                    ui.global::<Session>().set_snackbar(t(key));
                }
            }
            _ => return,
        }
        self.persist(ui);
    }

    fn open_link(&mut self, ui: &App, link: &str) {
        if let Some(reference) = link.strip_prefix("attachment/") {
            let session = ui.global::<Session>();
            let info = match self.sheets.last() {
                Some(Sheet::Record(_)) => session.get_sheet(),
                None if self.detail.is_some() => session.get_detail(),
                _ => return,
            };
            if !reference.is_empty()
                && (info.attachments.iter().any(|row| row.id == link)
                    || info.kind == DetailKind::Thread
                        && info.rows.iter().any(|row| row.id == link))
            {
                self.open_file(ui, FileRequest::Attachment(reference.into()));
            }
        } else if self.mode != Mode::Production
            && self
                .data
                .as_ref()
                .is_some_and(|data| view::document(data, link).is_some())
        {
            self.push_sheet(ui, Sheet::Document(link.into()));
        } else if let Some(url) = safe_https(link) {
            if self.mode != Mode::Production
                && url.domain().is_some_and(|host| host.ends_with(".example"))
            {
                self.snack(ui, "mock-document");
                return;
            }
            if self.services.open_url(url.as_str()).is_err() {
                self.snack(ui, "open-failed");
            }
        } else {
            self.snack(ui, "open-failed");
        }
    }

    fn clear_file(&mut self, ui: &App) {
        self.file = None;
        self.file_request = None;
        self.file_path = None;
        let session = ui.global::<Session>();
        session.set_file_loading(false);
        session.set_file_shareable(false);
        session.set_snackbar_retry(false);
    }

    fn open_file(&mut self, ui: &App, file: FileRequest) {
        if !self.files_allowed() {
            return;
        }
        let Some(scope) = self.scope.clone() else {
            return;
        };
        let provider = self.provider.clone();
        let epoch = self.scope_epoch;
        if self.file.is_some() {
            return;
        }
        self.file_request = Some(file.clone());
        ui.global::<Session>().set_file_loading(true);
        self.file = Some(self.worker.start(
            ui,
            async move { provider.file(scope, file).await },
            move |id, result| Response::File(epoch, id, result),
        ));
    }

    pub(super) fn finish_file(&mut self, ui: &App, result: Result<OpenFile, ProviderError>) {
        ui.global::<Session>().set_file_loading(false);
        match result {
            Ok(file) => {
                // The download is on disk. When the platform cannot open it,
                // the screen offers to open it again, not the message.
                self.file_request = None;
                match open_resolved(self.services.as_ref(), &file, FILE_HAND_OFF) {
                    Err(failure) => self.snack(ui, failure.key()),
                    // Where the platform lends the download it shares it too.
                    Ok(()) if FILE_HAND_OFF => {
                        if let OpenFile::PrivatePath(path) = file {
                            self.file_path = Some(path);
                            ui.global::<Session>().set_file_shareable(true);
                        }
                    }
                    Ok(()) => {}
                }
            }
            Err(error) => {
                self.snack(ui, error_key(error));
                if retryable(error) {
                    ui.global::<Session>().set_snackbar_retry(true);
                } else {
                    self.file_request = None;
                }
            }
        }
    }

    pub(super) fn action(&mut self, ui: &App, action: &str, id: &str) {
        let session = ui.global::<Session>();
        match action {
            "drawer" => {
                session.set_drawer(true);
                return;
            }
            "toggle-drawer-group" => {
                if let Some(group) = id.strip_prefix("group:") {
                    let expanded = self.drawer_groups.get(group).copied().unwrap_or(true);
                    self.drawer_groups.insert(group.into(), !expanded);
                    view::nav(ui, self);
                }
                return;
            }
            "account" => {
                self.account_management = false;
                session.set_drawer(false);
                self.push_sheet(ui, Sheet::Account);
                return;
            }
            "dismiss" => {
                self.hide_snackbar(ui);
                return;
            }
            "retry-file" if session.get_snackbar_retry() => {
                if let Some(file) = self.file_request.take() {
                    self.action(ui, "dismiss", "");
                    self.open_file(ui, file);
                }
                return;
            }
            "share-file" => {
                if let Some(path) = self.file_path.clone() {
                    match share_resolved(self.services.as_ref(), &path) {
                        Err(failure @ ShareFailure::Gone) => {
                            // Nothing is left to share: the file is asked for again from the screen.
                            self.clear_file(ui);
                            self.snack(ui, failure.key());
                        }
                        Err(failure) => self.snack(ui, failure.key()),
                        Ok(()) => {}
                    }
                }
                return;
            }
            "setup" => {
                self.setup(ui, id);
                return;
            }
            "retry-discovery" if self.setup == "search" => {
                let query = self.school_query.clone();
                self.setup(ui, "search");
                self.school_query = query;
                self.render(ui);
                return;
            }
            "establishment"
                if self.setup == "search"
                    && self.establishments.iter().any(|(entry, _)| entry.url == id) =>
            {
                if let Some(address) = school_address(id) {
                    self.credentials.address = address;
                    self.setup_method = "search".into();
                    self.discover_spaces(ui);
                }
            }
            "space" if self.setup == "space" && matches!(id, "student" | "parent") => {
                let parent = id == "parent";
                let portal = self.mode != Mode::Production || self.provider.can_connect_portal();
                if self.spaces.contains(&parent) {
                    self.credentials.parent = parent;
                    self.setup(ui, "credentials");
                } else if self.portal_spaces.contains(&parent) && portal {
                    self.credentials.parent = parent;
                    self.setup_method = "portal".into();
                    self.setup(ui, "portal");
                }
            }
            "connect-portal" => {
                self.connect_portal(ui);
                self.render(ui);
                return;
            }
            "cancel-portal" if self.setup == "portal" => {
                self.setup(ui, "space");
                return;
            }
            "submit-address" if self.setup == "address" => {
                if let Some(address) = school_address(&self.credentials.address) {
                    self.credentials.address = address;
                    self.setup_method = "address".into();
                    self.discover_spaces(ui);
                } else {
                    self.setup_error = Some("invalid-address");
                }
            }
            "submit-qr" => self.connect_qr(ui),
            "connect" => self.connect(ui),
            "show-day" if self.destination == "home" && self.allowed("timetable") => {
                if let Ok(date) = id.parse::<NaiveDate>() {
                    self.select_date(date);
                    self.transition(ui, "timetable");
                }
                return;
            }
            "week-mode" => {
                self.restore_scroll(ui, 0.0);
                self.day_list = !self.day_list;
            }
            "week-today" => {
                self.restore_scroll(ui, 0.0);
                self.reset_calendar();
                self.activate_reads(ui);
            }
            "step-day" if self.destination == "timetable" => {
                let delta = id.parse::<i32>().unwrap_or(0);
                if delta != 0 {
                    let next = self.day as i32 + delta;
                    let max_day = if self.day > 4 { 6 } else { 4 };
                    if next < 0 {
                        self.week = self.week.saturating_sub(1).clamp(-130, 130);
                        self.day = 4;
                        self.activate_reads(ui);
                    } else if next > max_day {
                        self.week = self.week.saturating_add(1).clamp(-130, 130);
                        self.day = 0;
                        self.activate_reads(ui);
                    } else {
                        self.day = next as usize;
                    }
                    self.restore_scroll(ui, 0.0);
                }
            }
            "toggle-search" => {
                self.search_open = !self.search_open;
                if !self.search_open {
                    self.restore_scroll(ui, 0.0);
                    self.query.clear();
                    session.set_query(SharedString::default());
                }
                session.set_search_open(self.search_open);
            }
            "toggle-sim" => {
                self.sim_open = !self.sim_open;
            }
            "sim-reset" => {
                self.sim_score.clear();
                self.sim_out_of = "20".into();
                self.sim_weight = "1".into();
            }
            "sim-preset" => {
                self.sim_open = true;
                self.sim_score = id.into();
                if self.sim_out_of.trim().is_empty() {
                    self.sim_out_of = "20".into();
                }
            }
            "reset-filter" => {
                self.restore_scroll(ui, 0.0);
                self.filter = 0;
                self.query.clear();
            }
            "period" => {
                if let Some(tab) = self
                    .period_tab()
                    .filter(|tab| self.period_options(*tab).iter().any(|row| row.id == id))
                {
                    self.restore_scroll(ui, 0.0);
                    self.periods.insert(tab, id.into());
                    self.activate_reads(ui);
                }
            }
            "lesson" => {
                self.open_record(ui, "lesson", id, true);
                return;
            }
            "homework" => {
                self.open_record(ui, "homework", id, true);
                return;
            }
            "grade" | "row"
                if id.starts_with("assessment/")
                    && matches!(
                        view::canonical_destination(self.destination.as_str()),
                        "grades" | "home"
                    ) =>
            {
                self.open_record(ui, "assessment", id, false);
                return;
            }
            "grade" => {
                self.open_record(ui, "grade", id, true);
                return;
            }
            "toggle-homework" => {
                self.toggle_homework(ui, id);
                return;
            }
            "row" => match view::canonical_destination(self.destination.as_str()) {
                "grades" => {
                    self.open_record(ui, "grade", id, true);
                    return;
                }
                "teachers" => self.compose(ui, id, false),
                "settings" => self.settings(ui, id),
                "identity" if id == "copy" => {
                    if let Some((_, student)) = self
                        .identity()
                        .filter(|(_, student)| !student.ical_url.is_empty())
                    {
                        ui.invoke_copy_link(student.ical_url.as_str().into());
                        self.snack(ui, "calendar-copied");
                    }
                }
                "identity" if id.starts_with("copy-text:") => {
                    if let Some(value) = id.strip_prefix("copy-text:") {
                        ui.invoke_copy_link(value.into());
                        self.snack(ui, "copied");
                    }
                }
                page => {
                    if let Some(kind) = [
                        "homework",
                        "skills",
                        "reports",
                        "attendance",
                        "messages",
                        "news",
                        "agenda",
                        "lesson-log",
                        "documents",
                        "digital-textbooks",
                        "pedagogical-forums",
                        "contents-resources",
                    ]
                    .into_iter()
                    .find(|kind| *kind == page)
                    {
                        self.open_record(ui, kind, id, true);
                        return;
                    }
                }
            },
            "compose" => self.compose(ui, "", false),
            "pick-recipient" if self.draft.is_some() => {
                self.start_recipient_read(ui);
                self.push_sheet(ui, Sheet::Recipient);
                return;
            }
            "send" => self.send_message(ui),
            "open-link" => {
                self.open_link(ui, id);
                return;
            }
            "retry-detail" => {
                let route = match self.sheets.last() {
                    Some(Sheet::Record(route)) => Some(route),
                    None => self.detail.as_ref(),
                    _ => None,
                };
                if let Some(key) = route.and_then(|route| self.detail_read_key(route)) {
                    let key = ReadKey::Detail(key);
                    if self
                        .reads
                        .get(&key)
                        .and_then(|state| state.error)
                        .is_some_and(retryable)
                    {
                        self.start_read(ui, key, ReadMode::Force);
                        self.reproject_overlays(ui);
                    }
                }
                return;
            }
            "detail-row" => self.detail_row(ui, id),
            "detail-primary" => match if session.get_sheet_open() {
                session.get_sheet().kind
            } else {
                session.get_detail_page()
            } {
                DetailKind::Homework => {
                    if let Some(Sheet::Record(route)) = self.sheets.last().cloned() {
                        if route.kind == "homework" && self.scope.as_ref() == Some(&route.scope) {
                            self.toggle_homework(ui, &route.id);
                        }
                    }
                    return;
                }
                DetailKind::Account => self.setup(ui, "welcome"),
                DetailKind::Thread => self.compose(ui, "", true),
                DetailKind::Report => {
                    if let Some(route) = self.detail.clone().filter(|route| {
                        route.kind == "reports" && !session.get_detail().action.is_empty()
                    }) {
                        if self.mode == Mode::Production {
                            self.open_file(ui, FileRequest::Report(route.id));
                        } else {
                            self.snack(ui, "mock-document");
                        }
                    }
                }
                DetailKind::RemoveAccount
                    if matches!(self.sheets.last(), Some(Sheet::RemoveAccount))
                        && self.mode != Mode::Production =>
                {
                    self.roster.retain(|row| row.id != self.account);
                    let account = self
                        .roster
                        .first()
                        .map_or_else(String::new, |row| row.id.clone());
                    self.select_scope(ui, account, None);
                    self.snack(ui, "account-removed");
                }
                DetailKind::RemoveAccount
                    if matches!(self.sheets.last(), Some(Sheet::RemoveAccount)) =>
                {
                    // The provider takes the account away; the list follows its reply.
                    let provider = self.provider.clone();
                    let id = self.account.clone();
                    let removed = id.clone();
                    self.worker.detached(
                        ui,
                        async move { provider.remove_account(removed).await },
                        move |_, result| Response::Removed(id, result),
                    );
                }
                _ => {}
            },
            _ => return,
        }
        self.render(ui);
        self.reproject_overlays(ui);
    }
}

pub(super) fn route_target(route: &SchoolRoute) -> (&'static str, &'static str, Option<&str>) {
    match route {
        SchoolRoute::Home => ("home", "", None),
        SchoolRoute::Timetable { lesson, .. } => ("timetable", "lesson", lesson.as_deref()),
        SchoolRoute::Homework(id) => ("homework", "homework", id.as_deref()),
        SchoolRoute::Grades(id) => ("grades", "grade", id.as_deref()),
        SchoolRoute::Skills(id) => ("skills", "skills", id.as_deref()),
        SchoolRoute::Reports(id) => ("reports", "reports", id.as_deref()),
        SchoolRoute::Attendance(id) => ("attendance", "attendance", id.as_deref()),
        SchoolRoute::Messages(id) => ("messages", "messages", id.as_deref()),
        SchoolRoute::News(id) => ("news", "news", id.as_deref()),
        SchoolRoute::Menus => ("menus", "", None),
        SchoolRoute::Teachers => ("teachers", "", None),
        SchoolRoute::Identity => ("identity", "", None),
        SchoolRoute::Settings => ("settings", "", None),
        SchoolRoute::Agenda(id) => ("agenda", "agenda", id.as_deref()),
        SchoolRoute::LessonLog(id) => ("lesson-log", "lesson-log", id.as_deref()),
        SchoolRoute::Documents(id) => ("documents", "documents", id.as_deref()),
        SchoolRoute::DigitalTextbooks(id) => {
            ("digital-textbooks", "digital-textbooks", id.as_deref())
        }
        SchoolRoute::PedagogicalForums(id) => {
            ("pedagogical-forums", "pedagogical-forums", id.as_deref())
        }
        SchoolRoute::ContentsResources(id) => {
            ("contents-resources", "contents-resources", id.as_deref())
        }
    }
}

fn record_destination(kind: &str) -> &str {
    match kind {
        "lesson" => "timetable",
        "grade" | "assessment" => "grades",
        other => other,
    }
}

pub(super) fn safe_https(input: &str) -> Option<Url> {
    let url = Url::parse(input.trim()).ok()?;
    (url.scheme() == "https"
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn school_address(input: &str) -> Option<String> {
    let url = safe_https(input)?;
    (url.query().is_none() && url.fragment().is_none()).then(|| url.into())
}

/// Whether the platform hands the downloads of the app to other applications
/// itself. Android does: another application cannot read a path in the
/// private cache, so the file goes through the platform, which lends it for
/// that one opening. Elsewhere a link to the file opens in the application
/// the system picks.
const FILE_HAND_OFF: bool = cfg!(target_os = "android");

/// Why the platform did not open a resolved file.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum OpenFailure {
    /// No installed application opens a file of that kind.
    NoApplication,
    /// The platform refused the file or the link, or the provider answered
    /// with an address the platform does not lend.
    Refused,
}

impl OpenFailure {
    /// The message that says what went wrong.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::NoApplication => "open-no-app",
            Self::Refused => "open-failed",
        }
    }
}

/// Opens a file the provider resolved for the user, in another application.
/// A download of the app goes to the platform where it hands files over,
/// typed by its name, and as a link elsewhere. A link of the platform opens
/// as it is.
pub(super) fn open_resolved(
    services: &dyn Services,
    file: &OpenFile,
    hand_off: bool,
) -> Result<(), OpenFailure> {
    let open_link = |address: &str| services.open_url(address).map_err(|_| OpenFailure::Refused);
    match file {
        // Another scheme would send the user to a page of the network in the
        // name of a download.
        OpenFile::ContentUri(address) if content_link(address) => open_link(address),
        OpenFile::ContentUri(_) => Err(OpenFailure::Refused),
        OpenFile::PrivatePath(path) if hand_off => {
            services.open_file(path, mime_type(path)).map_err(|error| {
                match error.starts_with(crate::platform::NO_APP_FOR_FILE) {
                    // How the platform says that no application takes the file.
                    true => OpenFailure::NoApplication,
                    false => OpenFailure::Refused,
                }
            })
        }
        OpenFile::PrivatePath(path) => Url::from_file_path(path)
            .map_err(|_| OpenFailure::Refused)
            .and_then(|url| open_link(url.as_str())),
    }
}

/// Whether an address is a link of the platform to a file it lends.
fn content_link(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| url.scheme() == "content" && url.has_host())
}

/// Why a download could not be shared.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ShareFailure {
    /// The system emptied the cache: the download is no longer on disk.
    Gone,
    /// The platform could not share the file.
    Refused,
}

impl ShareFailure {
    /// The message that says what went wrong.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Gone => "file-gone",
            Self::Refused => "share-failed",
        }
    }
}

/// Shares a download the user opened through the platform, typed by its
/// name. The platform serves it from the cache, which the system may empty
/// meanwhile, so the file is looked for first: its absence has its own
/// message, where the platform would only refuse.
pub(super) fn share_resolved(services: &dyn Services, path: &Path) -> Result<(), ShareFailure> {
    if !path.is_file() {
        return Err(ShareFailure::Gone);
    }
    services
        .share_file(path, mime_type(path))
        .map_err(|_| ShareFailure::Refused)
}

/// The MIME type of a download, read from the extension of its name whatever
/// its case. Empty for an extension that is not listed: the system then
/// reads the type from the name itself.
pub(super) fn mime_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(OsStr::to_str).unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "tif" | "tiff" => "image/tiff",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "rtf" => "application/rtf",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/x-wav",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "json" => "application/json",
        "xml" => "application/xml",
        _ => "",
    }
}
