//! School scope, navigation, and the worker-to-Slint bridge.

mod actions;
mod live;
mod mock;
pub mod model;
mod presentation;
mod preview;
pub mod provider;
mod strings;
mod theme;
mod timetable;
mod worker;

use std::cell::Cell;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime};
use slint::{ComponentHandle, SharedString, TimerMode};

use crate::{
    platform::{self, Services},
    ui::{App, Backend, Detail, DetailKind, HomeData, PageData, Session, Tr, WeekData},
};

pub use preview::{prepare_preview, preview_pages};

use self::{
    mock::{MockCondition, MockProvider},
    model::*,
    presentation as view,
    provider::*,
    strings::{count, t},
    theme::Appearance,
    worker::{DiscussionIndex, PreparedRead, Response, Ticket, Worker},
};

const NOTIFICATION_CATEGORIES: &[(&str, &str)] = &[
    ("grades", "tab-grades"),
    ("homework", "tab-homework"),
    ("attendance", "tab-attendance"),
    ("timetable", "tab-timetable"),
    ("news", "tab-news"),
    ("messages", "tab-messages"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Production,
    Demo,
    Preview,
}

#[derive(Default)]
struct ReadState {
    ticket: Option<Ticket>,
    freshness: Option<Freshness>,
    error: Option<ProviderError>,
}

#[derive(Clone)]
enum Sheet {
    Account,
    Picker(String),
    Record(RecordRoute),
    Document(String),
    Recipient,
    Scanner,
    RemoveAccount,
}

#[derive(Clone)]
struct RecordRoute {
    scope: Scope,
    kind: &'static str,
    id: String,
}

#[derive(Default)]
struct Draft {
    target: Option<MessageTarget>,
    recipient: String,
    subject: String,
    body: String,
}

struct State {
    services: Arc<dyn Services>,
    provider: Arc<dyn DataProvider>,
    worker: Worker,
    mode: Mode,
    demo_condition: MockCondition,
    account: String,
    child: String,
    default_account: String,
    roster: Vec<ClientInfo>,
    temporary_account: Option<String>,
    /// The last startup record that names the account to open, kept while a
    /// session the user chose not to keep is the active account.
    restore_point: Startup,
    remembered_children: HashMap<String, String>,
    scope: Option<Scope>,
    scope_epoch: u64,
    data: Option<SchoolData>,
    reads: HashMap<ReadKey, ReadState>,
    detail_resources: HashMap<DetailKey, SchoolResource>,
    writes: HashMap<(Scope, WriteKind, String), u64>,
    optimistic_homework: HashMap<String, bool>,
    uncertain_sends: HashSet<Scope>,
    file: Option<Ticket>,
    file_request: Option<FileRequest>,
    /// The download the user opened from the open record, which the platform
    /// can share until the record closes.
    file_path: Option<PathBuf>,
    destination: String,
    history: Vec<String>,
    periods: HashMap<PeriodTab, String>,
    week: i32,
    day: usize,
    last_school_day: Option<NaiveDate>,
    day_list: bool,
    filter: usize,
    menu_day: usize,
    appearance: Appearance,
    language: String,
    query: String,
    search_open: bool,
    school_query: String,
    sim_open: bool,
    sim_score: String,
    sim_out_of: String,
    sim_weight: String,
    discussion_search: HashMap<String, DiscussionIndex>,
    setup: String,
    setup_method: String,
    setup_error: Option<&'static str>,
    /// A neutral line on a setup screen, such as a portal sign-in the user
    /// gave up: an outcome that is not an error.
    setup_notice: Option<&'static str>,
    compose_error: Option<&'static str>,
    setup_ticket: Option<Ticket>,
    startup: Option<Ticket>,
    roster_refresh: Option<Ticket>,
    priming: bool,
    plain_link: Option<SchoolRoute>,
    notifications: Option<std::collections::BTreeSet<String>>,
    sync_minutes: Option<u64>,
    /// School destinations hidden by the user in the navigation settings.
    hidden_destinations: HashSet<String>,
    /// Expansion state of the drawer's grouped destinations.
    drawer_groups: HashMap<String, bool>,
    /// The spaces of the address that take a PRONOTE password.
    spaces: Vec<bool>,
    /// The spaces of the address whose sign-in goes through the school
    /// portal.
    portal_spaces: Vec<bool>,
    /// The sign-ins in flight, with whether each asked to keep its account:
    /// a reply that comes after nobody waits for it any more needs it.
    sign_ins: Vec<(u64, bool)>,
    qr_payload: Option<String>,
    scan_generation: i32,
    save_busy: bool,
    save_again: bool,
    scroll_offset: f32,
    scroll_save: slint::Timer,
    pending_route: Option<SchoolRoute>,
    pending_intent: Option<NotificationTarget>,
    establishments: Vec<(Establishment, String)>,
    account_management: bool,
    sheets: Vec<Sheet>,
    detail: Option<RecordRoute>,
    draft: Option<Draft>,
    credentials: Credentials,
    qr_code: String,
    snackbar: slint::Timer,
    snackbar_id: Option<&'static str>,
    snackbar_timeout: Duration,
    sheet_exit: slint::Timer,
    detail_exit: slint::Timer,
    snackbar_exit: slint::Timer,
    clock: slint::Timer,
    links: slint::Timer,
    /// Ends the wait of the interface for the sign-in in flight. The sign-in
    /// itself goes on.
    sign_in_watch: slint::Timer,
}

impl State {
    fn new(provider: Arc<dyn DataProvider>, mode: Mode) -> anyhow::Result<Self> {
        let services = platform::services();
        let language = std::env::var("RUSTNOTE_LANG").unwrap_or_else(|_| services.system_locale());
        Ok(Self {
            services,
            provider,
            worker: Worker::new()?,
            mode,
            demo_condition: match std::env::var("RUSTNOTE_MOCK").as_deref() {
                Ok("offline") => MockCondition::Stale,
                Ok("error") => MockCondition::Failed,
                _ => MockCondition::Connected,
            },
            account: String::new(),
            child: String::new(),
            default_account: String::new(),
            roster: Vec::new(),
            temporary_account: None,
            restore_point: Startup::default(),
            remembered_children: HashMap::new(),
            scope: None,
            scope_epoch: 0,
            data: None,
            reads: HashMap::new(),
            detail_resources: HashMap::new(),
            writes: HashMap::new(),
            optimistic_homework: HashMap::new(),
            uncertain_sends: HashSet::new(),
            file: None,
            file_request: None,
            file_path: None,
            destination: "home".into(),
            history: Vec::new(),
            periods: HashMap::new(),
            week: 0,
            day: 0,
            last_school_day: None,
            day_list: false,
            filter: 0,
            menu_day: 0,
            appearance: Appearance::default(),
            language,
            query: String::new(),
            search_open: false,
            school_query: String::new(),
            sim_open: false,
            sim_score: String::new(),
            sim_out_of: "20".into(),
            sim_weight: "1".into(),
            discussion_search: HashMap::new(),
            setup: "welcome".into(),
            setup_method: String::new(),
            setup_error: None,
            setup_notice: None,
            compose_error: None,
            setup_ticket: None,
            startup: None,
            roster_refresh: None,
            priming: false,
            plain_link: None,
            notifications: None,
            sync_minutes: None,
            hidden_destinations: HashSet::new(),
            drawer_groups: HashMap::new(),
            spaces: vec![false, true],
            portal_spaces: Vec::new(),
            sign_ins: Vec::new(),
            qr_payload: None,
            scan_generation: 0,
            save_busy: false,
            save_again: false,
            scroll_offset: 0.0,
            scroll_save: slint::Timer::default(),
            pending_route: None,
            pending_intent: None,
            establishments: Vec::new(),
            account_management: false,
            sheets: Vec::new(),
            detail: None,
            draft: None,
            credentials: Credentials::default(),
            qr_code: String::new(),
            snackbar: slint::Timer::default(),
            snackbar_id: None,
            // The start replaces it with what the system recommends.
            snackbar_timeout: MIN_SNACKBAR_TIMEOUT,
            sheet_exit: slint::Timer::default(),
            detail_exit: slint::Timer::default(),
            snackbar_exit: slint::Timer::default(),
            clock: slint::Timer::default(),
            links: slint::Timer::default(),
            sign_in_watch: slint::Timer::default(),
        })
    }

    fn apply_locale(&mut self, ui: &App, language: &str) {
        let locale = pronote_i18n::pick_locale(language);
        self.language = locale.id.into();
        pronote_i18n::set_locale(locale.id);
        ui.global::<Tr>().set_lang(locale.id.into());
    }

    fn account_info(&self) -> Option<&ClientInfo> {
        self.account_by_id(&self.account)
    }

    fn identity(&self) -> Option<(&ClientInfo, &Student)> {
        self.identity_for(&self.account, &self.child)
    }

    fn account_by_id(&self, id: &str) -> Option<&ClientInfo> {
        let mut matches = self
            .roster
            .iter()
            .filter(|item| !id.is_empty() && item.id == id);
        matches.next().filter(|_| matches.next().is_none())
    }

    fn identity_for(&self, account: &str, child: &str) -> Option<(&ClientInfo, &Student)> {
        let account = self.account_by_id(account)?;
        let mut matches = account
            .children
            .iter()
            .filter(|item| !child.is_empty() && item.id == child);
        Some((
            account,
            matches.next().filter(|_| matches.next().is_none())?,
        ))
    }

    fn allowed(&self, destination: &str) -> bool {
        let destination = view::canonical_destination(destination);
        matches!(destination, "home" | "settings")
            || self
                .identity()
                .is_some_and(|(_, student)| student.access.tabs.contains(destination))
    }

    fn visible(&self, destination: &str) -> bool {
        self.allowed(destination)
            && !self.hidden_destinations.contains(destination)
            && !self
                .hidden_destinations
                .contains(view::canonical_destination(destination))
    }

    fn can_write(&self, kind: WriteKind) -> bool {
        let destination = match kind {
            WriteKind::Homework => "homework",
            WriteKind::ReadThread | WriteKind::Send => "messages",
            WriteKind::ReadNews | WriteKind::Vote => "news",
        };
        self.allowed(destination)
            && self
                .identity()
                .is_some_and(|(_, student)| student.access.writes.contains(&kind))
    }

    fn files_allowed(&self) -> bool {
        self.identity()
            .is_some_and(|(_, student)| student.access.files)
    }

    fn now(&self) -> NaiveDateTime {
        self.provider.school_now(self.scope.as_ref())
    }

    fn today(&self) -> NaiveDate {
        self.now().date()
    }

    fn reset_calendar(&mut self) {
        let today = self.today();
        let weekday = today.weekday().num_days_from_monday() as usize;
        self.last_school_day = Some(today);
        self.week = 0;
        self.day = weekday;
        self.menu_day = weekday.min(4);
    }

    fn clock_tick(&mut self, ui: &App) {
        if self.scope.is_none() {
            return;
        }
        let today = self.today();
        let previous = self.last_school_day.replace(today);
        let day_changed = previous != Some(today);
        if day_changed {
            if self.week == 0
                && previous
                    .is_some_and(|date| self.day == date.weekday().num_days_from_monday() as usize)
            {
                self.day = today.weekday().num_days_from_monday() as usize;
            }
            self.activate_reads(ui);
        }
        match view::canonical_destination(self.destination.as_str()) {
            "home" => view::home(ui, self, self.data.as_ref().expect("active school data")),
            "timetable" => view::week(ui, self, self.data.as_ref().expect("active school data")),
            _ if day_changed => self.render(ui),
            _ => {}
        }
        self.render_status(ui);
    }

    fn period_tab(&self) -> Option<PeriodTab> {
        match view::canonical_destination(self.destination.as_str()) {
            "grades" => Some(PeriodTab::Grades),
            "skills" => Some(PeriodTab::Skills),
            "reports" => Some(PeriodTab::Reports),
            _ => None,
        }
    }

    fn period_options(&self, tab: PeriodTab) -> &[Period] {
        self.data.as_ref().map_or(&[], |data| match tab {
            PeriodTab::Grades => &data.grade_periods,
            PeriodTab::Skills => &data.skill_periods,
            PeriodTab::Reports => &data.report_periods,
        })
    }

    fn period(&self, tab: PeriodTab) -> Option<&Period> {
        let periods = self.period_options(tab);
        if let Some(selected) = self.periods.get(&tab) {
            if let Some(period) = periods.iter().find(|period| period.id == *selected) {
                return Some(period);
            }
        }
        periods
            .iter()
            .find(|period| period.current)
            .or_else(|| {
                let today = self.today();
                periods.iter().find(|period| {
                    period
                        .starts
                        .zip(period.ends)
                        .is_some_and(|(start, end)| (start..=end).contains(&today))
                })
            })
            .or_else(|| periods.first())
    }

    fn week_range(&self, offset: i32) -> (NaiveDate, NaiveDate) {
        let first = timetable::week(self.today(), offset);
        (first, first + Days::new(6))
    }

    fn week_key(&self, offset: i32) -> ReadKey {
        let (first, last) = self.week_range(offset);
        ReadKey::Timetable { first, last }
    }

    fn requested(&self) -> Vec<ReadKey> {
        if self.scope.is_none() {
            return Vec::new();
        }
        let homework = || ReadKey::Homework {
            today: self.today(),
        };
        let mut keys = match view::canonical_destination(self.destination.as_str()) {
            "home" if self.provider.reads_home() => {
                // The home page carries a few attendance events and only today's
                // lessons. Fetch the attendance record and the current (or next,
                // on weekends) week's timetable so Home can switch to the next
                // school day once today's last class finishes.
                let mut keys = vec![ReadKey::Home];
                if self.allowed("timetable") {
                    let week_offset = if self.today().weekday().num_days_from_monday() >= 5 {
                        1
                    } else {
                        0
                    };
                    keys.push(self.week_key(week_offset));
                }
                if self.allowed("attendance") {
                    keys.push(ReadKey::Attendance);
                }
                keys
            }
            "home" => [
                ("timetable", self.week_key(0)),
                ("homework", homework()),
                ("grades", ReadKey::Grades(None)),
                ("messages", ReadKey::Messages),
                ("news", ReadKey::News),
                ("attendance", ReadKey::Attendance),
            ]
            .into_iter()
            .filter(|(page, _)| self.allowed(page))
            .map(|(_, key)| key)
            .collect(),
            "timetable" => vec![self.week_key(self.week)],
            "homework" => vec![homework()],
            "grades" | "skills" | "reports" => {
                let tab = self.period_tab().expect("period tab");
                let mut keys = vec![ReadKey::Periods(tab)];
                if self
                    .reads
                    .get(&keys[0])
                    .is_some_and(|state| state.freshness.is_some())
                {
                    if let Some(period) = self.period(tab) {
                        keys.push(match tab {
                            PeriodTab::Grades => ReadKey::Grades(Some(period.id.clone())),
                            PeriodTab::Skills => ReadKey::Skills(Some(period.id.clone())),
                            PeriodTab::Reports => ReadKey::Reports(Some(period.id.clone())),
                        });
                    }
                }
                keys
            }
            "attendance" => vec![ReadKey::Attendance],
            "identity" if self.provider.needs_identity() => vec![ReadKey::Identity],
            "messages" => vec![ReadKey::Messages],
            "news" => vec![ReadKey::News],
            "menus" => vec![ReadKey::Menus(timetable::monday(self.today()))],
            "teachers" => vec![ReadKey::Teachers],
            "agenda" | "lesson-log" => {
                let (first, last) = self.week_range(self.week);
                vec![
                    if view::canonical_destination(self.destination.as_str()) == "agenda" {
                        ReadKey::Agenda { first, last }
                    } else {
                        ReadKey::LessonLog { first, last }
                    },
                ]
            }
            "contents-resources" => {
                let (first, last) = self.week_range(self.week);
                vec![ReadKey::ContentsResources { first, last }]
            }
            "documents" => vec![ReadKey::Documents],
            "digital-textbooks" => vec![ReadKey::DigitalTextbooks],
            "pedagogical-forums" => vec![ReadKey::PedagogicalForums],
            _ => Vec::new(),
        };
        if self.draft.is_some() && self.allowed("teachers") && !keys.contains(&ReadKey::Teachers) {
            keys.push(ReadKey::Teachers);
        }
        let detail = self
            .detail
            .as_ref()
            .into_iter()
            .chain(self.sheets.iter().filter_map(|sheet| match sheet {
                Sheet::Record(route) => Some(route),
                _ => None,
            }));
        for key in detail.filter_map(|route| self.detail_read_key(route)) {
            let key = ReadKey::Detail(key);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    fn start_read(&mut self, ui: &App, key: ReadKey, mode: ReadMode) {
        let Some(scope) = self.scope.clone() else {
            return;
        };
        let provider = self.provider.clone();
        let epoch = self.scope_epoch;
        if self.priming && mode == ReadMode::CacheOnly {
            let result = self.worker.local(provider.read(scope, key.clone(), mode));
            let mut state = ReadState::default();
            if let Ok(resource) = result {
                let fresh = resource.freshness;
                let prepared = PreparedRead::new(resource);
                if self.accept_resource(&key, prepared.resource.data) {
                    state.freshness = Some(fresh);
                    if key == ReadKey::Messages {
                        self.discussion_search = prepared.discussions;
                    }
                }
            }
            self.reads.insert(key, state);
            return;
        }
        let read_key = key.clone();
        let state = self.reads.entry(key.clone()).or_default();
        if let Some(ticket) = state.ticket.take() {
            ticket.abort();
        }
        state.error = None;
        state.ticket = Some(self.worker.start(
            ui,
            async move {
                provider
                    .read(scope, read_key, mode)
                    .await
                    .map(PreparedRead::new)
            },
            move |id, result| Response::Read(epoch, id, key, mode, Box::new(result)),
        ));
    }

    /// Starts what the current page needs and does not have yet. A page
    /// that was left keeps its data and the state of its reads, so it shows
    /// again at once instead of a placeholder. The reads of a record end
    /// with the record.
    fn activate_reads(&mut self, ui: &App) {
        if self.mode == Mode::Preview {
            return;
        }
        let keys = self.requested();
        let closed = self
            .reads
            .keys()
            .filter(|key| matches!(key, ReadKey::Detail(_)) && !keys.contains(key))
            .cloned()
            .collect::<Vec<_>>();
        for key in closed {
            self.reads.remove(&key);
            self.clear_resource(&key);
        }
        for key in keys {
            self.discard_previous_selection(&key);
            // A key that was not read yet is read from the storage first.
            // Its entry may exist from a read that landed on another page.
            // An entry with an error was read: reading it again here, at
            // each read that lands, would never stop.
            let unread = self.reads.get(&key).is_none_or(|state| {
                state.ticket.is_none() && state.freshness.is_none() && state.error.is_none()
            });
            if unread {
                self.start_read(ui, key, ReadMode::CacheOnly);
            }
        }
    }

    // SchoolData stores one range per page. When that slot changes, an
    // earlier range's freshness would suppress its next read on the way back.
    fn discard_previous_selection(&mut self, key: &ReadKey) {
        if !matches!(
            key,
            ReadKey::Timetable { .. }
                | ReadKey::Homework { .. }
                | ReadKey::Grades(_)
                | ReadKey::Skills(_)
                | ReadKey::Reports(_)
                | ReadKey::Menus(_)
                | ReadKey::Agenda { .. }
                | ReadKey::LessonLog { .. }
                | ReadKey::ContentsResources { .. }
        ) {
            return;
        }
        let previous = self
            .reads
            .keys()
            .find(|other| {
                *other != key && std::mem::discriminant(*other) == std::mem::discriminant(key)
            })
            .cloned();
        if let Some(previous) = previous {
            self.reads.remove(&previous);
            self.clear_resource(&previous);
        }
    }

    /// Reads the current page again where it has data and nothing is in
    /// flight. A page that is entered shows what it already has, then what
    /// the instance answers.
    fn refresh_entered(&mut self, ui: &App) {
        if self.mode == Mode::Preview {
            return;
        }
        let keys = self
            .requested()
            .into_iter()
            .filter(|key| {
                self.reads
                    .get(key)
                    .is_some_and(|state| state.ticket.is_none())
            })
            .collect::<Vec<_>>();
        for key in keys {
            self.start_read(ui, key, ReadMode::Normal);
        }
    }

    fn clear_resource(&mut self, key: &ReadKey) {
        let value = match key {
            ReadKey::Home => SchoolResource::Home(Box::default()),
            ReadKey::Identity => SchoolResource::Identity(Identity::default()),
            ReadKey::Timetable { .. } => SchoolResource::Timetable(Timetable::default()),
            ReadKey::Homework { .. } => SchoolResource::Homework(Vec::new()),
            ReadKey::Periods(_) => SchoolResource::Periods(Vec::new()),
            ReadKey::Grades(_) => SchoolResource::Grades(Vec::new()),
            ReadKey::Skills(_) => SchoolResource::Skills(Vec::new()),
            ReadKey::Reports(_) => SchoolResource::Reports(Vec::new()),
            ReadKey::Attendance => SchoolResource::Attendance(Attendance::default()),
            ReadKey::Messages => {
                self.discussion_search.clear();
                SchoolResource::Messages(Vec::new())
            }
            ReadKey::News => SchoolResource::News(Vec::new()),
            ReadKey::Menus(_) => SchoolResource::Menus(Vec::new()),
            ReadKey::Teachers => SchoolResource::Teachers(Vec::new()),
            ReadKey::Agenda { .. } => SchoolResource::Agenda(Vec::new()),
            ReadKey::LessonLog { .. } => SchoolResource::LessonLog(Vec::new()),
            ReadKey::ContentsResources { .. } => SchoolResource::ContentsResources(Vec::new()),
            ReadKey::Documents => SchoolResource::Documents(Vec::new()),
            ReadKey::DigitalTextbooks => SchoolResource::DigitalTextbooks(Vec::new()),
            ReadKey::PedagogicalForums => SchoolResource::PedagogicalForums(Vec::new()),
            ReadKey::Detail(key) => {
                self.detail_resources.remove(key);
                return;
            }
        };
        self.accept_resource(key, value);
    }

    fn accept_resource(&mut self, key: &ReadKey, value: SchoolResource) -> bool {
        let Some(data) = self.data.as_mut() else {
            return false;
        };
        match (key, value) {
            (ReadKey::Home, SchoolResource::Home(value)) => {
                // The home page carries its lessons, the homework, the
                // latest grades, the discussions, the news and the attendance
                // of a few days. The rest of the data in memory comes from
                // the reads of the other pages and stays, as does the record
                // the attendance read brought. The attendance of the home
                // page is a short list of events.
                let record = self
                    .reads
                    .get(&ReadKey::Attendance)
                    .is_some_and(|status| status.freshness.is_some())
                    .then(|| std::mem::take(&mut data.attendance));
                let existing_future: Vec<Lesson> = data
                    .timetable
                    .lessons
                    .iter()
                    .filter(|lesson| {
                        value
                            .home_date
                            .is_none_or(|home_day| lesson.starts.date() != home_day)
                    })
                    .cloned()
                    .collect();
                let existing_slots = std::mem::take(&mut data.timetable.slots);
                data.home_date = value.home_date;
                data.timetable = value.timetable;
                if data.timetable.slots.is_empty() {
                    data.timetable.slots = existing_slots;
                }
                for lesson in existing_future {
                    if !data.timetable.lessons.iter().any(|row| row.id == lesson.id) {
                        data.timetable.lessons.push(lesson);
                    }
                }
                data.homework = value.homework;
                data.discussions = value.discussions;
                data.information = value.information;
                data.attendance = value.attendance;
                data.home_grades = value.home_grades;
                data.home_menus = value.home_menus;
                data.outside_connection_hours = value.outside_connection_hours;
                data.documents_to_sign = value.documents_to_sign;
                data.school_links = value.school_links;
                if let Some(record) = record {
                    data.attendance = record;
                }
            }
            (ReadKey::Identity, SchoolResource::Identity(value)) => data.identity = value,
            (ReadKey::Timetable { .. }, SchoolResource::Timetable(mut value)) => {
                if self.destination == "home" {
                    if let Some(home_day) = data.home_date {
                        let existing_today: Vec<Lesson> = data
                            .timetable
                            .lessons
                            .iter()
                            .filter(|lesson| lesson.starts.date() == home_day)
                            .cloned()
                            .collect();
                        if !existing_today.is_empty() {
                            value
                                .lessons
                                .retain(|lesson| lesson.starts.date() != home_day);
                            value.lessons.extend(existing_today);
                        }
                    }
                }
                data.timetable = value;
            }
            (ReadKey::Homework { .. }, SchoolResource::Homework(value)) => data.homework = value,
            (ReadKey::Periods(tab), SchoolResource::Periods(value)) => match tab {
                PeriodTab::Grades => data.grade_periods = value,
                PeriodTab::Skills => data.skill_periods = value,
                PeriodTab::Reports => data.report_periods = value,
            },
            (ReadKey::Grades(_), SchoolResource::Grades(value)) => data.grades = value,
            (ReadKey::Skills(_), SchoolResource::Skills(value)) => data.evaluations = value,
            (ReadKey::Reports(_), SchoolResource::Reports(value)) => data.reports = value,
            (ReadKey::Attendance, SchoolResource::Attendance(value)) => data.attendance = value,
            (ReadKey::Messages, SchoolResource::Messages(value)) => data.discussions = value,
            (ReadKey::News, SchoolResource::News(value)) => data.information = value,
            (ReadKey::Menus(_), SchoolResource::Menus(value)) => data.menus = value,
            (ReadKey::Teachers, SchoolResource::Teachers(value)) => data.teachers = value,
            (ReadKey::Agenda { .. }, SchoolResource::Agenda(value)) => data.agenda = value,
            (ReadKey::LessonLog { .. }, SchoolResource::LessonLog(value)) => {
                data.lesson_log = value
            }
            (ReadKey::ContentsResources { .. }, SchoolResource::ContentsResources(value)) => {
                data.contents_resources = value
            }
            (ReadKey::Documents, SchoolResource::Documents(value)) => data.documents = value,
            (ReadKey::DigitalTextbooks, SchoolResource::DigitalTextbooks(value)) => {
                data.digital_textbooks = value
            }
            (ReadKey::PedagogicalForums, SchoolResource::PedagogicalForums(value)) => {
                data.pedagogical_forums = value
            }
            (ReadKey::Detail(key), value) if detail_matches(key, &value) => {
                self.detail_resources.insert(key.clone(), value);
            }
            _ => return false,
        }
        true
    }

    fn refresh(&mut self, ui: &App) {
        self.refresh_keys(ui, self.requested());
    }

    fn retry(&mut self, ui: &App) {
        let keys = self
            .reads
            .iter()
            .filter_map(|(key, state)| {
                state
                    .error
                    .filter(|error| retryable(*error))
                    .map(|_| key.clone())
            })
            .collect();
        self.refresh_keys(ui, keys);
    }

    fn refresh_keys(&mut self, ui: &App, keys: Vec<ReadKey>) {
        for key in keys {
            if self
                .reads
                .get(&key)
                .is_none_or(|state| state.ticket.is_none())
            {
                self.start_read(ui, key, ReadMode::Force);
            }
        }
        self.render_status(ui);
    }

    fn read_finished(
        &mut self,
        ui: &App,
        epoch: u64,
        id: u64,
        key: ReadKey,
        mode: ReadMode,
        result: Result<PreparedRead, ProviderError>,
    ) {
        let previous = {
            let Some(state) = self.reads.get_mut(&key) else {
                return;
            };
            if epoch != self.scope_epoch || !worker::matches(&state.ticket, id) {
                return;
            }
            state.ticket = None;
            state.freshness
        };
        // The page that asked for the read was left while it was in flight.
        // Its data would take the place of what the page shown reads: the
        // lessons of the home page are those of a day and those of the
        // timetable those of a week, in one field. The page asks again when
        // it is entered.
        if !self.requested().contains(&key) {
            return;
        }
        let mut error = None;
        match result {
            Ok(PreparedRead {
                resource,
                discussions,
            }) => {
                if let Freshness::Stale { cause, .. } = resource.freshness {
                    error = cause;
                }
                // A replay of stored data must not replace a more recent response.
                if resource.freshness.supersedes(previous) {
                    if self.accept_resource(&key, resource.data) {
                        if key == ReadKey::Messages {
                            self.discussion_search = discussions;
                        }
                        self.reads.get_mut(&key).expect("active read").freshness =
                            Some(resource.freshness);
                    } else {
                        error = Some(ProviderError::Unavailable);
                    }
                }
            }
            Err(error_value) => error = Some(error_value),
        }
        if mode == ReadMode::CacheOnly {
            self.start_read(ui, key.clone(), ReadMode::Normal);
        } else if let Some(error) = error {
            let state = self.reads.get_mut(&key).expect("active read");
            state.error = Some(error);
            if matches!(error, ProviderError::Forbidden | ProviderError::Unsupported) {
                state.freshness = None;
                self.clear_resource(&key);
            }
        }
        if matches!(key, ReadKey::Detail(_)) {
            self.reproject_overlays(ui);
            return;
        }
        self.activate_reads(ui);
        self.try_route(ui);
        self.render(ui);
        self.reproject_overlays(ui);
    }

    fn render_status(&self, ui: &App) {
        let session = ui.global::<Session>();
        // The status is that of the page shown: a page that was left keeps
        // its reads, and they do not speak here.
        let shown = self.requested();
        let page_reads = || {
            self.reads
                .iter()
                .filter(|(key, _)| shown.contains(key) && !matches!(key, ReadKey::Detail(_)))
                .map(|(_, status)| status)
        };
        let pending = page_reads().any(|status| status.ticket.is_some());
        let available = page_reads().any(|status| status.freshness.is_some());
        let errors = || page_reads().filter_map(|status| status.error);
        let error = errors().min_by_key(|error| error_key(*error));
        let age = page_reads()
            .filter_map(|status| status.freshness?.fetched_at())
            .min();
        let home = self.destination == "home";
        let offline = available && errors().any(|error| error == ProviderError::Offline);
        session.set_loading(pending && !available && self.detail.is_none() && self.draft.is_none());
        session.set_refreshing(pending && available);
        session.set_error(if !pending && !available {
            error.map(|error| t(error_key(error))).unwrap_or_default()
        } else {
            SharedString::default()
        });
        session.set_can_retry(errors().any(retryable));
        session.set_offline(if offline {
            t("no-network")
        } else {
            SharedString::default()
        });
        session.set_resource_issue(if available || home && pending {
            errors()
                .filter(|error| *error != ProviderError::Offline)
                .min_by_key(|error| error_key(*error))
                .map(|error| t(error_key(error)))
                .unwrap_or_default()
        } else {
            SharedString::default()
        });
        session.set_cache_age(
            // The age of the data is a fact worth a line when the data is
            // old, or old and nothing can renew it, not on every page all
            // the time.
            age.filter(|fetched_at| {
                let age = chrono::Utc::now() - fetched_at;
                age > if offline {
                    OFFLINE_AGE_AFTER
                } else {
                    STALE_AFTER
                }
            })
            .map(|fetched_at| {
                count(
                    "cached-age",
                    (chrono::Utc::now() - fetched_at).num_minutes().max(0),
                )
            })
            .unwrap_or_default(),
        );
    }

    fn render(&self, ui: &App) {
        let session = ui.global::<Session>();
        session.set_setup(self.setup.as_str().into());
        session.set_setup_error(self.setup_error.map(t).unwrap_or_default());
        session.set_setup_notice(self.setup_notice.map(t).unwrap_or_default());
        session.set_portal(
            self.setup_method == "portal" && matches!(self.setup.as_str(), "portal" | "connecting"),
        );
        session.set_compose_error(self.compose_error.map(t).unwrap_or_default());
        session.set_query(self.query.as_str().into());
        session.set_school_query(self.school_query.as_str().into());
        session.set_address(self.credentials.address.as_str().into());
        session.set_username(self.credentials.username.as_str().into());
        session.set_remember(self.credentials.remember);
        session.set_demo(self.mode != Mode::Production);
        session.set_can_connect(self.provider.can_connect());
        session.set_can_scan(self.mode != Mode::Production || self.provider.can_scan());
        // A delegated space is offered through the portal where the
        // platform can open its browser.
        let portal = self.mode != Mode::Production || self.provider.can_connect_portal();
        let offered = |parent: bool| {
            self.spaces.contains(&parent) || portal && self.portal_spaces.contains(&parent)
        };
        let delegated =
            |parent: bool| !self.spaces.contains(&parent) && self.portal_spaces.contains(&parent);
        session.set_student_space(offered(false));
        session.set_parent_space(offered(true));
        session.set_student_delegated(delegated(false));
        session.set_parent_delegated(delegated(true));
        session.set_can_discover(self.provider.can_discover());
        session.set_can_send(self.can_write(WriteKind::Send));
        session.set_can_mark_homework(self.can_write(WriteKind::Homework));
        session.set_child_required(!self.account.is_empty() && self.scope.is_none());
        view::nav(ui, self);
        let empty = SchoolData::default();
        let data = self.data.as_ref().unwrap_or(&empty);
        match view::canonical_destination(self.destination.as_str()) {
            "home" => view::home(ui, self, data),
            "timetable" => view::week(ui, self, data),
            _ => view::page(ui, self, data),
        }
        self.render_status(ui);
    }

    fn clear_scope(&mut self, ui: &App) {
        self.scope_epoch += 1;
        self.scope = None;
        self.data = None;
        self.reads.clear();
        self.detail_resources.clear();
        self.file = None;
        self.setup_ticket = None;
        self.optimistic_homework.clear();
        self.discussion_search.clear();
        self.periods.clear();
        self.history.clear();
        self.pending_route = None;
        self.clear_overlays(ui);
        self.restore_scroll(ui, 0.0);
        self.day_list = false;
        self.filter = 0;
        self.query.clear();
        self.search_open = false;
        ui.global::<Session>().set_search_open(false);
        self.credentials.password = String::new();
        self.school_query.clear();
        self.snackbar.stop();
        self.snackbar_exit.stop();
        self.snackbar_id = None;
        let session = ui.global::<Session>();
        session.set_snackbar(SharedString::default());
        session.set_snackbar_shown(false);
        session.set_password(SharedString::default());
        let home = ui.global::<HomeData>();
        home.set_lessons(Default::default());
        home.set_homework(Default::default());
        home.set_grades(Default::default());
        home.set_notices(Default::default());
        home.set_school_links(Default::default());
        home.set_updates(Default::default());
        let week = ui.global::<WeekData>();
        week.set_slots(Default::default());
        week.set_days(Default::default());
        week.set_lessons(Default::default());
        week.set_hours(Default::default());
        let page = ui.global::<PageData>();
        page.set_rows(Default::default());
        page.set_periods(Default::default());
        page.set_summary(SharedString::default());
        page.set_summary_meta(SharedString::default());
        page.set_summary_tag(SharedString::default());
        page.set_summary_value(SharedString::default());
        page.set_days(Default::default());
    }

    fn select_scope(&mut self, ui: &App, account: String, child: Option<String>) {
        self.clear_scope(ui);
        if let Some(temporary) = self.temporary_account.take_if(|id| id != &account) {
            self.roster.retain(|row| row.id != temporary);
            self.remembered_children.remove(&temporary);
        }
        self.account = account;
        self.child = child
            .or_else(|| {
                self.account_info()
                    .filter(|account| !account.parent && account.children.len() == 1)
                    .map(|account| account.children[0].id.clone())
            })
            .unwrap_or_default();
        if self.identity().is_some() {
            self.scope = Some(Scope {
                account: self.account.clone(),
                child: self.child.clone(),
            });
            self.remembered_children
                .insert(self.account.clone(), self.child.clone());
            self.data = Some(SchoolData::default());
            self.setup.clear();
        } else if self.account_info().is_some() {
            self.child.clear();
            self.remembered_children.remove(&self.account);
            self.setup.clear();
            self.sheets.push(Sheet::Account);
        } else {
            self.account.clear();
            self.child.clear();
            self.setup = "welcome".into();
        }
        self.reset_calendar();
        self.destination = "home".into();
        self.refresh_roster(ui);
        self.activate_reads(ui);
        self.render(ui);
        self.reproject_overlays(ui);
    }

    fn start(&mut self, ui: &App) {
        if self.provider.primes_cache() {
            self.priming = true;
            let result = self.worker.local(Self::startup_read(self.provider.clone()));
            self.restore_startup(ui, result);
            // Period data can enable a second cache read for the restored page.
            self.activate_reads(ui);
            self.try_route(ui);
            self.priming = false;
            for key in self.reads.keys().cloned().collect::<Vec<_>>() {
                self.start_read(ui, key, ReadMode::Force);
            }
            self.render(ui);
            self.reproject_overlays(ui);
        } else {
            self.load_startup(ui);
        }
    }

    /// Reads the saved accounts and the startup record on the worker.
    async fn startup_read(
        provider: Arc<dyn DataProvider>,
    ) -> Result<(Startup, Vec<ClientInfo>), ProviderError> {
        let roster = provider.accounts().await?.data;
        Ok((provider.startup().await.unwrap_or_default(), roster))
    }

    /// Asks the worker for the saved accounts and the startup record.
    fn load_startup(&mut self, ui: &App) {
        let read = Self::startup_read(self.provider.clone());
        self.startup = Some(self.worker.start(ui, read, Response::Startup));
    }

    fn needs_roster(&self, account: &str) -> bool {
        self.provider.reads_home()
            && self
                .account_by_id(account)
                .is_some_and(|row| row.children.is_empty())
    }

    fn refresh_roster(&mut self, ui: &App) {
        if self.mode != Mode::Production || self.account.is_empty() || !self.provider.reads_home() {
            return;
        }
        let provider = self.provider.clone();
        let account = self.account.clone();
        let requested = account.clone();
        let epoch = self.scope_epoch;
        self.roster_refresh = Some(self.worker.start(
            ui,
            async move { provider.refresh_account(requested).await },
            move |id, result| Response::Roster(epoch, id, account, result),
        ));
    }

    fn roster_finished(
        &mut self,
        ui: &App,
        epoch: u64,
        id: u64,
        account: String,
        result: Result<Option<ClientInfo>, ProviderError>,
    ) {
        if self.scope_epoch != epoch || !worker::matches(&self.roster_refresh, id) {
            return;
        }
        self.roster_refresh = None;
        match result {
            Ok(Some(client)) if client.id == account => {
                if let Some(row) = self.roster.iter_mut().find(|row| row.id == account) {
                    *row = client;
                }
                if let Some(target) = self
                    .pending_intent
                    .take()
                    .filter(|target| self.can_open_target(target))
                {
                    self.receive_intent(ui, target);
                } else if self.identity().is_none()
                    && (self.scope.is_some()
                        || self
                            .account_info()
                            .is_some_and(|row| !row.parent && row.children.len() == 1))
                {
                    self.select_scope(ui, account, None);
                } else {
                    if !self.valid_destination(&self.destination) && self.scope.is_some() {
                        self.navigate(ui, "home", false);
                    }
                    self.clock_tick(ui);
                }
                self.open_plain_link(ui);
            }
            Err(error) if self.scope.is_none() => self.snack(ui, error_key(error)),
            _ => {}
        }
        self.render(ui);
        self.reproject_overlays(ui);
    }

    fn startup_finished(
        &mut self,
        ui: &App,
        id: u64,
        result: Result<(Startup, Vec<ClientInfo>), ProviderError>,
    ) {
        if !worker::matches(&self.startup, id) {
            return;
        }
        self.startup = None;
        self.restore_startup(ui, result);
    }

    fn restore_startup(
        &mut self,
        ui: &App,
        result: Result<(Startup, Vec<ClientInfo>), ProviderError>,
    ) {
        match result {
            Ok((startup, roster)) => {
                self.restore_point = startup.clone();
                self.roster = roster;
                self.notifications = startup.notification_categories;
                self.sync_minutes = startup.sync_minutes;
                self.hidden_destinations = startup.hidden_destinations;
                self.appearance = Appearance {
                    mode: startup.theme_mode.min(2),
                    seed: startup.theme_seed.filter(|i| *i < theme::SEEDS.len()),
                    reduced: startup.reduced_motion,
                    system_reduced: self.appearance.system_reduced,
                };
                if let Some(language) = startup.language {
                    self.apply_locale(ui, &language);
                }
                self.apply_appearance(ui);
                self.default_account = startup.account.clone().unwrap_or_default();
                let target = self.pending_intent.take().filter(|target| {
                    self.can_open_target(target) || self.needs_roster(&target.scope.account)
                });
                if let Some(target) = target {
                    self.receive_intent(ui, target);
                } else if let Some(account) = startup
                    .account
                    .filter(|id| self.account_by_id(id).is_some())
                {
                    if self.needs_roster(&account) {
                        if let Some(child) = startup.child.clone() {
                            self.pending_intent = Some(NotificationTarget {
                                scope: Scope {
                                    account: account.clone(),
                                    child,
                                },
                                route: startup.route.clone().unwrap_or(SchoolRoute::Home),
                            });
                        }
                    }
                    self.select_scope(ui, account, startup.child);
                    if self.scope.is_some() {
                        self.periods = startup.periods;
                        if matches!(
                            startup.route,
                            Some(
                                SchoolRoute::Timetable { .. }
                                    | SchoolRoute::Agenda(_)
                                    | SchoolRoute::LessonLog(_)
                            )
                        ) {
                            self.week = startup.week_offset.clamp(-130, 130);
                            self.day = startup.day.min(6);
                            self.day_list = startup.day_list;
                        }
                        self.pending_route = startup.route;
                        let restore_scroll = self.pending_route.as_ref().is_some_and(|route| {
                            let (destination, _, _) = actions::route_target(route);
                            self.allowed(destination)
                        });
                        self.activate_route(ui, startup.filter);
                        if restore_scroll {
                            self.restore_scroll(ui, startup.scroll_offset);
                            self.persist(ui);
                        }
                    }
                } else if !self.roster.is_empty() {
                    self.setup.clear();
                    self.sheets.push(Sheet::Account);
                }
            }
            Err(error) => self.setup_error = Some(error_key(error)),
        }
        self.open_plain_link(ui);
        self.render(ui);
        self.reproject_overlays(ui);
    }

    /// Takes the link the platform holds, if any. A target names its account
    /// and child; a page opens in the active account and waits for one.
    fn take_platform_link(&mut self) -> Link {
        match self.services.take_deep_link() {
            Some(platform::Route::Scoped(target)) => {
                self.plain_link = None;
                Link::Target(target)
            }
            Some(route) => match school_route(route) {
                Some(route) => {
                    self.plain_link = Some(route);
                    Link::Page
                }
                None => Link::None,
            },
            None => Link::None,
        }
    }

    /// Applies a target the platform holds. Its account may have been saved
    /// since the start, by the platform or by a sign-in the controller did
    /// not make: the saved accounts are read again before the target is
    /// set aside.
    fn receive_target(&mut self, ui: &App, target: NotificationTarget) {
        if self.mode != Mode::Production {
            return;
        }
        if self.startup.is_none()
            && (self.scope.is_none() || self.account_by_id(&target.scope.account).is_none())
        {
            self.pending_intent = Some(target);
            self.reload_roster(ui);
            return;
        }
        self.receive_intent(ui, target);
    }

    /// Applies a page link. It opens in the active account; without one the
    /// saved accounts are read again, for one saved since the start, and the
    /// page then waits for the account the start restores.
    fn receive_page(&mut self, ui: &App, page: &str) {
        let Some(route) = page_route(page) else {
            return;
        };
        self.plain_link = Some(route);
        self.open_page_link(ui);
    }

    /// Applies the page link that waits.
    fn open_page_link(&mut self, ui: &App) {
        self.open_plain_link(ui);
        if self.mode == Mode::Production && self.scope.is_none() {
            self.reload_roster(ui);
        }
    }

    /// Reads the saved accounts and the startup record again while the
    /// interface is up. What they restore applies the link that waits.
    fn reload_roster(&mut self, ui: &App) {
        if self.startup.is_some() {
            return;
        }
        self.load_startup(ui);
    }

    fn open_plain_link(&mut self, ui: &App) {
        if let (Some(scope), Some(route)) = (self.scope.clone(), self.plain_link.clone()) {
            self.plain_link = None;
            self.receive_intent(ui, NotificationTarget { scope, route });
        }
    }

    fn persist(&mut self, ui: &App) {
        if self.mode != Mode::Production || self.startup.is_some() || self.priming {
            return;
        }
        if self.save_busy {
            self.save_again = true;
            return;
        }
        self.save_busy = true;
        self.save_again = false;
        let can_restore = self.temporary_account.as_deref() != Some(&self.account);
        // A session the user chose not to keep does not become the account
        // the next start opens. The record of the account that was kept
        // before stays in it; the settings follow the session.
        let kept = if can_restore {
            Startup::default()
        } else {
            self.restore_point.clone()
        };
        let startup = Startup {
            account: if can_restore {
                (!self.account.is_empty()).then(|| self.account.clone())
            } else {
                kept.account.clone()
            },
            child: if can_restore {
                self.scope.as_ref().map(|scope| scope.child.clone())
            } else {
                kept.child.clone()
            },
            route: if can_restore {
                self.current_route()
            } else {
                kept.route.clone()
            },
            language: Some(self.language.clone()),
            periods: if can_restore {
                self.periods.clone()
            } else {
                kept.periods.clone()
            },
            week_offset: if can_restore {
                self.week
            } else {
                kept.week_offset
            },
            day: if can_restore { self.day } else { kept.day },
            day_list: if can_restore {
                self.day_list
            } else {
                kept.day_list
            },
            filter: if can_restore {
                self.filter
            } else {
                kept.filter
            },
            theme_mode: self.appearance.mode,
            theme_seed: self.appearance.seed,
            reduced_motion: self.appearance.reduced,
            notification_categories: self.notifications.clone(),
            sync_minutes: self.sync_minutes,
            hidden_destinations: self.hidden_destinations.clone(),
            scroll_offset: if can_restore {
                self.scroll_offset
            } else {
                kept.scroll_offset
            },
        };
        if can_restore {
            self.restore_point = startup.clone();
        }
        let provider = self.provider.clone();
        self.worker.detached(
            ui,
            async move { provider.save_startup(startup).await },
            |_, result| Response::Saved(result),
        );
    }

    fn restore_scroll(&mut self, ui: &App, offset: f32) {
        self.scroll_save.stop();
        self.scroll_offset = if offset.is_finite() {
            offset.clamp(0.0, 100_000.0)
        } else {
            0.0
        };
        let session = ui.global::<Session>();
        session.set_scroll_offset(self.scroll_offset);
        session.set_scroll_request(session.get_scroll_request().wrapping_add(1));
        session.set_scrolled(self.scroll_offset > 0.0);
    }

    fn scroll(&mut self, ui: &App, offset: f32) {
        if self.scope.is_none()
            || !self.setup.is_empty()
            || self.detail.is_some()
            || self.draft.is_some()
            || !self.sheets.is_empty()
            || !offset.is_finite()
        {
            return;
        }
        let was_scrolled = self.scroll_offset > 0.0;
        self.scroll_offset = offset.clamp(0.0, 100_000.0);
        if was_scrolled != (self.scroll_offset > 0.0) {
            ui.global::<Session>().set_scrolled(!was_scrolled);
        }
        // Reuse the callback for the rest of the gesture.
        if self.scroll_save.running() {
            self.scroll_save.restart();
            return;
        }
        let weak = ui.as_weak();
        self.scroll_save.start(
            TimerMode::SingleShot,
            Duration::from_millis(250),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Backend>().invoke_save_position();
                }
            },
        );
    }

    fn received(&mut self, ui: &App) {
        while let Some(response) = self.worker.receive() {
            match response {
                Response::Startup(id, result) => self.startup_finished(ui, id, result),
                Response::Roster(epoch, id, account, result) => {
                    self.roster_finished(ui, epoch, id, account, result)
                }
                Response::LoginSpaces(id, result) => self.spaces_finished(ui, id, result),
                Response::Saved(result) => {
                    self.save_busy = false;
                    if let Err(error) = result {
                        self.snack(ui, error_key(error));
                    }
                    if self.save_again {
                        self.persist(ui);
                    }
                }
                Response::Read(epoch, id, key, mode, result) => {
                    self.read_finished(ui, epoch, id, key, mode, *result);
                }
                Response::Establishments(id, result) => self.discovery_finished(ui, id, result),
                Response::Connection(id, result) => self.connection_finished(ui, id, result),
                Response::Removed(id, result) => self.account_removed(ui, id, result),
                Response::Write(epoch, id, scope, mutation, result) => {
                    self.write_finished(ui, epoch, id, scope, mutation, result);
                }
                Response::File(epoch, id, result) => {
                    if epoch == self.scope_epoch && worker::matches(&self.file, id) {
                        self.file = None;
                        self.finish_file(ui, result);
                    }
                }
            }
        }
    }

    fn apply_appearance(&self, ui: &App) {
        theme::apply(ui, self.services.as_ref(), &self.appearance);
    }

    /// Applies what the system asks of the interface. The system and the user
    /// each reduce the motion; either one is enough. A snackbar that is up
    /// keeps its text and its actions and stays for the new time, counted
    /// from now, so that a longer time reaches the user who asked for it.
    fn set_accessibility(&mut self, ui: &App, reduced_motion: bool, snackbar_timeout: Duration) {
        self.appearance.system_reduced = reduced_motion;
        self.snackbar_timeout = snackbar_timeout;
        if self.snackbar_id.is_some() {
            self.arm_snackbar(ui);
        }
        self.apply_appearance(ui);
    }
}

/// The link the platform held when the controller took it.
enum Link {
    None,
    /// A page, which opens in the active account.
    Page,
    /// A page or a record of a named account and child.
    Target(NotificationTarget),
}

/// The page of a `rustnote://<page>` link, by its identifier.
fn page_route(page: &str) -> Option<SchoolRoute> {
    Some(match page {
        "home" => SchoolRoute::Home,
        "timetable" => SchoolRoute::Timetable {
            lesson: None,
            date: None,
        },
        "homework" => SchoolRoute::Homework(None),
        "grades" => SchoolRoute::Grades(None),
        "skills" => SchoolRoute::Skills(None),
        "reports" => SchoolRoute::Reports(None),
        "attendance" => SchoolRoute::Attendance(None),
        "messages" => SchoolRoute::Messages(None),
        "news" => SchoolRoute::News(None),
        "menus" => SchoolRoute::Menus,
        "teachers" => SchoolRoute::Teachers,
        "identity" => SchoolRoute::Identity,
        "settings" => SchoolRoute::Settings,
        "agenda" => SchoolRoute::Agenda(None),
        "lesson-log" => SchoolRoute::LessonLog(None),
        "contents-resources" => SchoolRoute::ContentsResources(None),
        "documents" => SchoolRoute::Documents(None),
        "digital-textbooks" => SchoolRoute::DigitalTextbooks(None),
        "pedagogical-forums" => SchoolRoute::PedagogicalForums(None),
        _ => return None,
    })
}

/// The route of a page link as the controller navigates to it. A target
/// carries its own route.
fn school_route(route: platform::Route) -> Option<SchoolRoute> {
    match route {
        platform::Route::Scoped(_) => None,
        route => page_route(route.id()),
    }
}

/// Moves the interface out of the system bars. The platform reports their
/// heights in physical pixels; the shell takes them in logical pixels.
fn apply_safe_area(ui: &App) {
    let services = platform::services();
    let scale = ui.window().scale_factor();
    let (top, bottom) = safe_lengths(services.safe_area_top(), services.safe_area_bottom(), scale);
    ui.set_safe_top(top);
    ui.set_safe_bottom(bottom);
    // On Android the window reports a density of 1 until its first layout.
    // Taken then, the pixel count would be used as logical pixels and push
    // the content down several times too far. Apply again shortly until the
    // density is known, within a bound so a density of 1 cannot loop.
    if cfg!(target_os = "android") && (top > 0.0 || bottom > 0.0) && scale <= 1.0 {
        let tries = SAFE_AREA_TRIES.with(Cell::get);
        if tries < 20 {
            SAFE_AREA_TRIES.with(|cell| cell.set(tries + 1));
            let weak = ui.as_weak();
            slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
                if let Some(ui) = weak.upgrade() {
                    apply_safe_area(&ui);
                }
            });
        }
    } else {
        SAFE_AREA_TRIES.with(|cell| cell.set(0));
    }
}

thread_local! {
    /// Re-applications of the safe area still waiting for the window density.
    static SAFE_AREA_TRIES: Cell<u32> = const { Cell::new(0) };
}

/// Heights in logical pixels for heights the platform reports in physical
/// pixels on a window of the given scale factor.
fn safe_lengths(top: u32, bottom: u32, scale: f32) -> (f32, f32) {
    if scale > 0.0 && scale.is_finite() {
        (top as f32 / scale, bottom as f32 / scale)
    } else {
        (0.0, 0.0)
    }
}

fn detail_matches(key: &DetailKey, value: &SchoolResource) -> bool {
    match (key, value) {
        (DetailKey::Lesson(id), SchoolResource::LessonContent(content)) => id == &content.lesson_id,
        (DetailKey::Discussion(id), SchoolResource::Discussion(thread)) => id == &thread.id,
        (DetailKey::Forum(id), SchoolResource::Discussion(thread)) => id == &thread.id,
        (DetailKey::Report(id), SchoolResource::Report(report)) => id == &report.period_id,
        _ => false,
    }
}

fn retryable(error: ProviderError) -> bool {
    !matches!(
        error,
        ProviderError::Forbidden | ProviderError::Unsupported | ProviderError::SignInRequired
    )
}

fn error_key(error: ProviderError) -> &'static str {
    match error {
        ProviderError::Offline => "no-network",
        ProviderError::WrongCredentials => "wrong-credentials",
        ProviderError::SignInRequired => "sign-in-required",
        ProviderError::Suspended => "suspended-address",
        ProviderError::RateLimited => "rate-limited",
        ProviderError::Forbidden => "access-denied",
        ProviderError::Unsupported => "feature-unavailable",
        ProviderError::Timeout => "request-timeout",
        ProviderError::InstanceUnavailable => "instance-unavailable",
        ProviderError::InstanceVersion => "instance-version",
        ProviderError::DelegatedSignIn => "delegated-sign-in",
        ProviderError::PortalCancelled => "portal-cancelled",
        ProviderError::PortalTimedOut => "portal-timeout",
        ProviderError::PortalPage => "portal-page",
        ProviderError::PortalRefused => "portal-refused",
        ProviderError::PortalNoToken => "portal-no-token",
        ProviderError::PortalUnavailable => "portal-unavailable",
        ProviderError::PortalFailed => "portal-failed",
        ProviderError::InvalidCode => "invalid-code",
        ProviderError::Unavailable | ProviderError::CacheMiss | ProviderError::TaskFailed => {
            "resource-unavailable"
        }
    }
}

/// Starts production by default. `RUSTNOTE_START=demo` selects fictional data.
pub fn boot(ui: &App) -> anyhow::Result<()> {
    let demo =
        cfg!(not(target_os = "android")) && std::env::var("RUSTNOTE_DEMO").as_deref() == Ok("1");
    boot_live(
        ui,
        live::LiveProvider::production(platform::services(), demo),
    )
}

fn boot_live(ui: &App, provider: live::LiveProvider) -> anyhow::Result<()> {
    boot_with_provider(ui, Arc::new(provider))
}

/// Starts the production controller with an injected data and storage adapter.
pub fn boot_with_provider(ui: &App, provider: Arc<dyn DataProvider>) -> anyhow::Result<()> {
    boot_with_target(ui, provider, None)
}

/// Starts with an optional cold notification tap, held until account validation.
pub fn boot_with_target(
    ui: &App,
    provider: Arc<dyn DataProvider>,
    target: Option<NotificationTarget>,
) -> anyhow::Result<()> {
    setup_controller(ui, provider, Mode::Production, target)
}

/// Opens a page of the active account on the Slint event thread, as a
/// `rustnote://<page>` link of the platform does. `page` is the identifier of
/// a page (`grades`, `timetable`, ...); anything else changes nothing.
pub fn open_page(ui: &App, page: &str) {
    ui.global::<Backend>().invoke_route(page.into());
}

/// Delivers a notification tap on the Slint event thread after startup.
pub fn deliver_notification(ui: &App, target: &NotificationTarget) -> anyhow::Result<()> {
    ui.global::<Backend>()
        .invoke_notification(serde_json::to_string(target)?.into());
    Ok(())
}

/// Reapplies system colour and dark mode after a platform configuration event.
pub fn appearance_changed(ui: &App) {
    ui.global::<Backend>().invoke_appearance_changed();
}

/// Shortest time a snackbar stays. A snackbar is the only confirmation of a
/// write, and it often carries the action to undo or retry it: eight seconds
/// is long enough to read the line and reach the action. A recommendation of
/// the system below it is not followed.
const MIN_SNACKBAR_TIMEOUT: Duration = Duration::from_secs(8);
/// The time a snackbar takes to sink back into the bar.
const SNACKBAR_EXIT: Duration = Duration::from_millis(200);
/// The age from which a page says when its data was saved.
const STALE_AFTER: chrono::Duration = chrono::Duration::minutes(30);
/// The age from which it says so when nothing renews the data.
const OFFLINE_AGE_AFTER: chrono::Duration = chrono::Duration::minutes(5);

/// The time a snackbar stays for a recommendation of the system, in
/// milliseconds: that time as it is, never shortened, and never under the
/// shortest time a message can be read in.
fn snackbar_duration(recommended_ms: u64) -> Duration {
    MIN_SNACKBAR_TIMEOUT.max(Duration::from_millis(recommended_ms))
}

/// Applies the current system motion preference and recommended snackbar timeout.
/// Call on the Slint thread at launch and when the system preferences change.
pub fn accessibility_changed(ui: &App, reduced_motion: bool, snackbar_timeout_ms: u32) {
    ui.global::<Backend>().invoke_accessibility_changed(
        reduced_motion,
        snackbar_timeout_ms.min(i32::MAX as u32) as i32,
    );
}

/// Reads what the system asks of the interface, whether it removes its
/// animations and how long a snackbar stays, and applies it.
fn apply_accessibility(ui: &App) {
    let services = platform::services();
    accessibility_changed(
        ui,
        services.reduced_motion(),
        u32::try_from(services.snackbar_timeout_ms()).unwrap_or(u32::MAX),
    );
}

fn setup_controller(
    ui: &App,
    provider: Arc<dyn DataProvider>,
    mode: Mode,
    target: Option<NotificationTarget>,
) -> anyhow::Result<()> {
    let backend = ui.global::<Backend>();
    if backend.get_initialized() {
        return Ok(());
    }
    if cfg!(target_os = "android") && mode != Mode::Preview {
        ui.set_platform_font_base(14.0);
    }
    let state = Rc::new(RefCell::new(State::new(provider, mode)?));
    if cfg!(target_os = "android") && mode != Mode::Preview {
        // The platform hears each step of the rendering. Where it asks for
        // another frame, the interface draws one at once: the splash of the
        // system waits for three frames, and nothing changes by itself
        // after the first.
        let services = platform::services();
        let weak = ui.as_weak();
        if let Err(error) = ui.window().set_rendering_notifier(move |state, _| {
            if services.rendering(state) {
                if let Some(ui) = weak.upgrade() {
                    ui.window().request_redraw();
                }
            }
        }) {
            log::warn!("the window draws without telling the platform: {error}");
        }
    }
    ui.global::<Tr>().on_get(|_language, key| t(&key));
    {
        let mut state = state.borrow_mut();
        let language = state.language.clone();
        state.apply_locale(ui, &language);
        state.apply_appearance(ui);
        state.pending_intent = target.or_else(|| match state.take_platform_link() {
            // A page of the link waits for the account the start restores.
            Link::Target(target) if mode == Mode::Production => Some(target),
            _ => None,
        });
        apply_safe_area(ui);
        {
            let weak = ui.as_weak();
            state.services.on_safe_area_changed(Arc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    apply_safe_area(&ui);
                }
            }));
        }
        {
            // A look change also moves the content: a new display density
            // changes the scale factor the safe area is divided by.
            let weak = ui.as_weak();
            state.services.on_look_changed(Arc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    apply_safe_area(&ui);
                    ui.global::<Backend>().invoke_appearance_changed();
                }
            }));
        }
        {
            // The system setting is read again at each change: the setting
            // itself says nothing about which of the two values moved.
            let weak = ui.as_weak();
            state.services.on_motion_setting_changed(Arc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    apply_accessibility(&ui);
                }
            }));
        }
    }
    macro_rules! callback {
        ($name:ident, [$($argument:ident),*], $body:expr, $default:expr) => {{
            let weak = ui.as_weak();
            let state = state.clone();
            backend.$name(move |$($argument),*| {
                if let Some(ui) = weak.upgrade() {
                    ($body)(&mut state.borrow_mut(), &ui $(,$argument)*)
                } else {
                    $default
                }
            });
        }};
        ($name:ident, [$($argument:ident),*], $body:expr) => {
            callback!($name, [$($argument),*], $body, ());
        };
    }
    callback!(on_received, [], State::received);
    callback!(
        on_scanned,
        [generation, payload],
        |state: &mut State, ui, generation: i32, payload: SharedString| {
            state.scanned(ui, generation, payload);
        }
    );
    callback!(on_refresh, [], State::refresh);
    callback!(on_retry, [], State::retry);
    callback!(on_back, [], State::back, false);
    callback!(on_select, [index], State::select);
    callback!(on_step, [offset], State::step);
    callback!(on_scroll, [offset], State::scroll);
    callback!(on_save_position, [], State::persist);
    callback!(on_sign_in_time_out, [], State::sign_in_time_out);
    callback!(
        on_finish_navigation,
        [page],
        |state: &mut State, ui, page: SharedString| state.navigate(ui, &page, true)
    );
    callback!(
        on_navigate,
        [page],
        |state: &mut State, ui, page: SharedString| state.transition(ui, &page)
    );
    callback!(
        on_action,
        [action, id],
        |state: &mut State, ui, action: SharedString, id: SharedString| state
            .action(ui, &action, &id)
    );
    callback!(
        on_edit,
        [key, value],
        |state: &mut State, ui, key: SharedString, value: SharedString| state
            .edit(ui, &key, &value)
    );
    callback!(
        on_notification,
        [value],
        |state: &mut State, ui, value: SharedString| {
            if let Ok(target) = serde_json::from_str(&value) {
                state.receive_target(ui, target);
            }
        }
    );
    callback!(
        on_route,
        [page],
        |state: &mut State, ui, page: SharedString| { state.receive_page(ui, &page) }
    );
    callback!(on_appearance_changed, [], |state: &mut State, ui| {
        state.apply_appearance(ui);
        if state.destination == "settings" {
            state.render(ui);
            state.reproject_overlays(ui);
        }
    });
    callback!(
        on_accessibility_changed,
        [reduced, timeout_ms],
        |state: &mut State, ui, reduced, timeout_ms: i32| {
            state.set_accessibility(ui, reduced, snackbar_duration(timeout_ms.max(0) as u64));
        }
    );
    // Before the first snackbar or animation: what the system asks holds
    // from the first frame.
    apply_accessibility(ui);
    if mode == Mode::Preview {
        callback!(
            on_capture,
            [page],
            |state: &mut State, ui, page: SharedString| state.capture(ui, &page)
        );
    }
    backend.set_initialized(true);
    {
        let mut state = state.borrow_mut();
        state.render(ui);
        if mode == Mode::Production {
            if std::env::var("RUSTNOTE_START").as_deref() == Ok("demo")
                && std::env::var("RUSTNOTE_DEMO").as_deref() != Ok("1")
            {
                state.enter_demo(ui);
            } else {
                state.start(ui);
            }
        }
    }
    if mode != Mode::Preview {
        let weak = ui.as_weak();
        let controller = Rc::downgrade(&state);
        state
            .borrow()
            .clock
            .start(TimerMode::Repeated, Duration::from_secs(30), move || {
                if let (Some(ui), Some(state)) = (weak.upgrade(), controller.upgrade()) {
                    state.borrow_mut().clock_tick(&ui);
                }
            });
    }
    if state.borrow().mode == Mode::Production {
        let weak = ui.as_weak();
        let controller = Rc::downgrade(&state);
        state
            .borrow()
            .links
            .start(TimerMode::Repeated, Duration::from_millis(500), move || {
                if let (Some(ui), Some(state)) = (weak.upgrade(), controller.upgrade()) {
                    let mut state = state.borrow_mut();
                    match state.take_platform_link() {
                        Link::Target(target) => state.receive_target(&ui, target),
                        Link::Page => state.open_page_link(&ui),
                        Link::None => state.open_plain_link(&ui),
                    }
                }
            });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
