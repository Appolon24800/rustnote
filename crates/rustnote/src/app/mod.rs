//! Navigation, memory-backed settings, and the worker-to-Slint bridge.

mod mock;
pub mod model;
mod presentation;
pub mod provider;
mod strings;
mod theme;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{mpsc, Arc},
    time::Duration,
};

use slint::{ComponentHandle, SharedString, TimerMode};

use crate::{
    platform::{self, Services},
    preview::Shot,
    ui::{App, Backend, Detail, Session, Tr},
};

use self::{
    mock::{MockCondition, MockProvider},
    model::*,
    presentation as view,
    provider::{DataProvider, Freshness, ProviderError, Resource},
    strings::{count, t},
    theme::Appearance,
};

struct SentMessage {
    thread: String,
    subject: String,
    recipient: String,
    message: Message,
}

enum Response {
    Data(u64, Box<Result<Resource<SchoolData>, ProviderError>>),
    Establishments(Result<Resource<Vec<Establishment>>, ProviderError>),
    Connection(u64, Result<Resource<ClientInfo>, ProviderError>),
}

struct State {
    services: Arc<dyn Services>,
    provider: Arc<dyn DataProvider>,
    runtime: tokio::runtime::Runtime,
    send: mpsc::Sender<Response>,
    receive: mpsc::Receiver<Response>,
    generation: u64,
    setup_generation: u64,
    data: Option<SchoolData>,
    freshness: Freshness,
    establishments: Vec<Establishment>,
    account: String,
    default_account: String,
    child: String,
    destination: String,
    period: usize,
    report_period: usize,
    filter: usize,
    week: i32,
    day: usize,
    day_list: bool,
    menu_day: usize,
    appearance: Appearance,
    notifications: [bool; 5],
    sync_interval: u32,
    biometric: bool,
    query: String,
    setup: String,
    setup_method: String,
    account_management: bool,
    capturing: bool,
    selection: String,
    sheets: Vec<Detail>,
    reply_to: Option<String>,
    credentials: Credentials,
    qr_code: String,
    edits: HashMap<String, bool>,
    read_threads: HashSet<String>,
    read_news: HashSet<String>,
    votes: HashMap<String, usize>,
    sent: Vec<SentMessage>,
    added: Vec<ClientInfo>,
    temporary_account: Option<ClientInfo>,
    removed: HashSet<String>,
    snackbar: slint::Timer,
    navigation: Rc<slint::Timer>,
    sync_timer: slint::Timer,
}

impl State {
    fn new(provider: Arc<dyn DataProvider>) -> anyhow::Result<Self> {
        let (send, receive) = mpsc::channel();
        Ok(Self {
            services: platform::services(),
            provider,
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_time()
                .thread_name("rustnote-data")
                .build()?,
            send,
            receive,
            generation: 0,
            setup_generation: 0,
            data: None,
            freshness: Freshness::Fresh,
            establishments: Vec::new(),
            account: "student".into(),
            default_account: "student".into(),
            child: "lea".into(),
            destination: "home".into(),
            period: 1,
            report_period: 0,
            filter: 0,
            week: 0,
            day: 3,
            day_list: false,
            menu_day: 3,
            appearance: Appearance::default(),
            notifications: [true; 5],
            sync_interval: 30,
            biometric: false,
            query: String::new(),
            setup: String::new(),
            setup_method: String::new(),
            account_management: false,
            capturing: false,
            selection: String::new(),
            sheets: Vec::new(),
            reply_to: None,
            credentials: Credentials {
                address: String::new(),
                username: String::new(),
                password: String::new(),
                parent: false,
                remember: true,
            },
            qr_code: String::new(),
            edits: HashMap::new(),
            read_threads: HashSet::new(),
            read_news: HashSet::new(),
            votes: HashMap::new(),
            sent: Vec::new(),
            added: Vec::new(),
            temporary_account: None,
            removed: HashSet::new(),
            snackbar: slint::Timer::default(),
            navigation: Rc::new(slint::Timer::default()),
            sync_timer: slint::Timer::default(),
        })
    }

    fn identity(&self) -> Option<(&ClientInfo, &Student)> {
        let data = self.data.as_ref()?;
        let account = data.accounts.iter().find(|item| item.id == self.account)?;
        let student = account
            .children
            .iter()
            .find(|item| item.id == self.child)
            .or_else(|| account.children.first())?;
        Some((account, student))
    }

    fn selected_period(&self) -> usize {
        if self.destination == "reports" {
            self.report_period
        } else {
            self.period
        }
    }

    fn cache_size(&self) -> f32 {
        self.data
            .as_ref()
            .and_then(|data| serde_json::to_vec(data).ok())
            .map_or(0.0, |bytes| bytes.len() as f32 / 1024.0)
    }

    fn set_locale(&self, ui: &App, language: &str) {
        let locale = pronote_i18n::pick_locale(language);
        pronote_i18n::set_locale(locale.id);
        ui.global::<Tr>().set_lang(locale.id.into());
    }

    fn render(&self, ui: &App) {
        let session = ui.global::<Session>();
        session.set_setup(self.setup.as_str().into());
        session.set_offline(match self.freshness {
            Freshness::Fresh => SharedString::default(),
            Freshness::Stale { fetched_at } => count(
                "offline-age",
                (mock::now() - fetched_at).num_minutes().max(0),
            ),
        });
        view::nav(ui, self);
        if let Some(data) = &self.data {
            match self.destination.as_str() {
                "home" => view::home(ui, self, data),
                "timetable" => view::week(ui, self, data),
                _ => view::page(ui, self, data),
            }
        }
        session.set_query(self.query.as_str().into());
    }

    fn accept_data(&mut self, resource: Resource<SchoolData>) {
        self.freshness = resource.freshness;
        let mut data = resource.data;
        data.accounts
            .retain(|account| !self.removed.contains(&account.id));
        for account in self.added.iter().chain(self.temporary_account.iter()) {
            if let Some(existing) = data
                .accounts
                .iter_mut()
                .find(|existing| existing.id == account.id)
            {
                *existing = account.clone();
            } else {
                data.accounts.push(account.clone());
            }
        }
        for item in &mut data.homework {
            if let Some(done) = self.edits.get(&item.id) {
                item.done = *done;
            }
        }
        for item in &mut data.discussions {
            if self.read_threads.contains(&item.id) {
                item.unread = 0;
            }
        }
        for item in &mut data.information {
            if self.read_news.contains(&item.id) {
                item.read = true;
            }
            if let Some(survey) = &mut item.survey {
                survey.response = self.votes.get(&item.id).copied();
            }
        }
        for sent in &self.sent {
            if let Some(item) = data
                .discussions
                .iter_mut()
                .find(|item| item.id == sent.thread)
            {
                item.messages.push(sent.message.clone());
            } else {
                data.discussions.insert(
                    0,
                    Discussion {
                        id: sent.thread.clone(),
                        subject: sent.subject.clone(),
                        correspondent: sent.recipient.clone(),
                        unread: 0,
                        closed: false,
                        messages: vec![sent.message.clone()],
                    },
                );
            }
        }
        self.data = Some(data);
    }

    fn request(
        &self,
        ui: &App,
        work: impl std::future::Future<Output = Response> + Send + 'static,
    ) {
        let sender = self.send.clone();
        let weak = ui.as_weak();
        self.runtime.spawn(async move {
            if sender.send(work.await).is_ok() {
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.global::<Backend>().invoke_received();
                    }
                });
            }
        });
    }

    fn schedule_sync(&self, ui: &App) {
        let weak = ui.as_weak();
        self.sync_timer.start(
            TimerMode::Repeated,
            Duration::from_secs(u64::from(self.sync_interval) * 60),
            move || {
                if let Some(ui) = weak.upgrade() {
                    let session = ui.global::<Session>();
                    if session.get_setup().is_empty() && !session.get_loading() {
                        ui.global::<Backend>().invoke_refresh();
                    }
                }
            },
        );
    }

    fn refresh(&mut self, ui: &App) {
        let session = ui.global::<Session>();
        session.set_error(SharedString::default());
        session.set_loading(true);
        self.generation += 1;
        let generation = self.generation;
        let provider = self.provider.clone();
        self.request(ui, async move {
            Response::Data(
                generation,
                Box::new(SchoolData::load(provider.as_ref()).await),
            )
        });
    }

    fn received(&mut self, ui: &App) {
        let session = ui.global::<Session>();
        while let Ok(response) = self.receive.try_recv() {
            match response {
                Response::Data(id, result) if id == self.generation => {
                    session.set_loading(false);
                    match *result {
                        Ok(data) => self.accept_data(data),
                        Err(error) if self.data.is_none() => session.set_error(error_text(error)),
                        Err(error) => self.snack(ui, error_text(error)),
                    }
                }
                Response::Establishments(Ok(result)) => {
                    session.set_searching(false);
                    self.establishments = result.data;
                    self.search_schools(ui);
                }
                Response::Establishments(Err(error)) => {
                    session.set_searching(false);
                    if self.setup == "search" {
                        session.set_setup_error(error_text(error));
                    }
                }
                Response::Connection(id, result)
                    if id == self.setup_generation && self.setup == "connecting" =>
                {
                    self.setup = match result {
                        Ok(result) => {
                            self.credentials.password.clear();
                            let account = result.data;
                            self.account = account.id.clone();
                            self.removed.remove(&account.id);
                            self.child.clear();
                            self.added.retain(|item| item.id != account.id);
                            self.temporary_account = None;
                            if self.credentials.remember {
                                self.added.push(account.clone());
                            } else {
                                self.temporary_account = Some(account.clone());
                            }
                            if let Some(data) = &mut self.data {
                                data.accounts.retain(|prior| prior.id != account.id);
                                data.accounts.push(account);
                            }
                            "success".into()
                        }
                        Err(error) => {
                            session.set_setup_error(error_text(error));
                            "credentials".into()
                        }
                    };
                }
                _ => {}
            }
        }
        self.render(ui);
    }

    fn navigate(&mut self, ui: &App, destination: &str) {
        self.navigation.stop();
        ui.global::<Session>().set_changing(false);
        if !view::DESTINATIONS.iter().any(|(id, _)| *id == destination) {
            return;
        }
        let session = ui.global::<Session>();
        session.set_drawer(false);
        session.set_detail_page(SharedString::default());
        session.set_detail(Detail::default());
        session.set_sheet(Detail::default());
        self.sheets.clear();
        self.destination = destination.into();
        self.filter = 0;
        self.query.clear();
        self.render(ui);
    }

    fn back(&mut self, ui: &App) {
        let session = ui.global::<Session>();
        session.set_setup_error(SharedString::default());
        if !session.get_sheet().kind.is_empty() {
            session.set_sheet(self.sheets.pop().unwrap_or_default());
        } else if session.get_drawer() {
            session.set_drawer(false);
        } else if !self.setup.is_empty() {
            self.setup = match self.setup.as_str() {
                "connecting" => {
                    self.setup_generation += 1;
                    "credentials"
                }
                "credentials" => {
                    self.credentials.password.clear();
                    "space"
                }
                "space" if !self.setup_method.is_empty() => self.setup_method.as_str(),
                "welcome" | "success" => "",
                _ => "welcome",
            }
            .into();
        } else if !session.get_detail_page().is_empty() {
            if let Some(thread) = self
                .reply_to
                .take()
                .filter(|_| session.get_detail_page() == "compose")
            {
                self.open(ui, "messages", &thread);
            } else {
                session.set_detail_page(SharedString::default());
                session.set_detail(Detail::default());
            }
        } else if self.destination != "home" {
            self.navigate(ui, "home");
        }
        self.render(ui);
    }

    fn snack(&self, ui: &App, message: SharedString) {
        ui.global::<Session>().set_snackbar(message);
        let weak = ui.as_weak();
        self.snackbar
            .start(TimerMode::SingleShot, Duration::from_secs(3), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Session>().set_snackbar(SharedString::default());
                }
            });
    }

    fn search_schools(&self, ui: &App) {
        let query = self.query.to_lowercase();
        ui.global::<Session>().set_establishments(view::list(
            self.establishments
                .iter()
                .filter(|item| {
                    format!("{} {}", item.name, item.town)
                        .to_lowercase()
                        .contains(&query)
                })
                .map(|item| {
                    view::entry(
                        &item.url,
                        "school",
                        &item.name,
                        format!(
                            "{} · {} km",
                            item.town,
                            strings::number(item.distance_km, 1)
                        ),
                    )
                }),
        ));
    }

    fn setup(&mut self, ui: &App, destination: &str) {
        let session = ui.global::<Session>();
        session.set_setup_error(SharedString::default());
        session.set_sheet(Detail::default());
        match destination {
            "qr" => {
                self.qr_code.clear();
                session.set_sheet(view::detail("scanner", "qr", t("setup-qr")));
                return;
            }
            "search" => {
                self.query.clear();
                session.set_searching(true);
                self.search_schools(ui);
                let provider = self.provider.clone();
                self.request(ui, async move {
                    Response::Establishments(provider.establishments().await)
                });
            }
            "welcome" => {
                self.credentials.username.clear();
                self.credentials.password.clear();
                self.credentials.remember = true;
                self.credentials.address.clear();
                session.set_address(SharedString::default());
            }
            "demo" | "finish" => {
                self.setup.clear();
                self.navigate(ui, "home");
                if self.data.is_none() && !session.get_loading() {
                    self.refresh(ui);
                }
                self.schedule_sync(ui);
                return;
            }
            "space" => {
                self.credentials.username.clear();
                self.credentials.password.clear();
            }
            _ => {}
        }
        self.setup = destination.into();
    }

    fn connect(&mut self, ui: &App) {
        if self.setup != "credentials" {
            return;
        }
        self.setup = "connecting".into();
        ui.global::<Session>()
            .set_setup_error(SharedString::default());
        self.setup_generation += 1;
        let generation = self.setup_generation;
        let provider = self.provider.clone();
        let credentials = self.credentials.clone();
        self.request(ui, async move {
            Response::Connection(generation, provider.connect(credentials).await)
        });
    }

    fn edit(&mut self, ui: &App, key: &str, value: &str) {
        let session = ui.global::<Session>();
        match key {
            "query" | "school-query" => {
                self.query = value.into();
                if key == "query" {
                    self.render(ui);
                } else {
                    self.search_schools(ui);
                }
            }
            "username" => self.credentials.username = value.into(),
            "password" => self.credentials.password = value.into(),
            "remember" => self.credentials.remember = value == "yes",
            "address" => self.credentials.address = value.into(),
            "qr-code" => self.qr_code = value.into(),
            "subject" => session.set_subject(value.into()),
            "message" => session.set_message(value.into()),
            _ => {}
        }
    }

    fn select(&mut self, ui: &App, index: usize) {
        match self.destination.as_str() {
            "timetable" => self.day = index.min(4),
            "menus" => self.menu_day = index.min(4),
            "news" | "attendance" => self.filter = index.min(3),
            "homework" | "messages" => self.filter = index.min(2),
            _ => {}
        }
        self.render(ui);
    }

    fn open(&mut self, ui: &App, kind: &str, id: &str) {
        let session = ui.global::<Session>();
        let period_index = self.selected_period();
        let Some(data) = &mut self.data else { return };
        let period = data.periods.get(period_index).map_or("", |item| &item.id);
        self.selection = id.into();
        let info = match kind {
            "lesson" => data
                .timetable
                .iter()
                .find(|item| item.id == id)
                .map(view::lesson_detail),
            "homework" => data
                .homework
                .iter()
                .find(|item| item.id == id)
                .map(view::homework_detail),
            "grade" => id.split_once('/').and_then(|(period, subject)| {
                data.grades
                    .iter()
                    .find(|item| item.period_id == period)
                    .and_then(|item| item.subjects.iter().find(|item| item.subject.id == subject))
                    .map(view::grade_detail)
            }),
            "skills" => view::skill_detail(data, period, id),
            "reports" => data
                .reports
                .iter()
                .find(|item| item.period_id == period && item.published.is_some())
                .map(view::report_detail),
            "attendance" => view::attendance_detail(&data.attendance, id),
            "messages" => data
                .discussions
                .iter_mut()
                .find(|item| item.id == id)
                .map(|item| {
                    if !self.capturing {
                        item.unread = 0;
                        self.read_threads.insert(id.into());
                    }
                    view::discussion_detail(item)
                }),
            "news" => data
                .information
                .iter_mut()
                .find(|item| item.id == id)
                .map(|item| {
                    if !self.capturing {
                        item.read = true;
                        self.read_news.insert(id.into());
                    }
                    view::article(item)
                }),
            _ => None,
        };
        if let Some(info) = info {
            if matches!(kind, "reports" | "messages" | "news" | "grade") {
                session.set_detail_page(info.kind.clone());
                session.set_detail(info);
            } else {
                session.set_sheet(info);
            }
        }
    }

    fn toggle_homework(&mut self, ui: &App, id: &str) {
        if let Some(item) = self
            .data
            .as_mut()
            .and_then(|data| data.homework.iter_mut().find(|item| item.id == id))
        {
            item.done = !item.done;
            self.edits.insert(id.into(), item.done);
            if ui.global::<Session>().get_sheet().kind == "homework" {
                ui.global::<Session>()
                    .set_sheet(view::homework_detail(item));
            }
            let message = t(if item.done {
                "homework-done"
            } else {
                "homework-undone"
            });
            self.snack(ui, message);
        }
    }

    fn compose(&mut self, ui: &App, recipient: &str, reply: bool) {
        let (name, subject, reply_id) = if reply {
            self.data
                .as_ref()
                .and_then(|data| {
                    data.discussions
                        .iter()
                        .find(|item| item.id == self.selection)
                })
                .map_or_else(
                    || (String::new(), String::new(), None),
                    |item| {
                        (
                            item.correspondent.clone(),
                            item.subject.clone(),
                            Some(item.id.clone()),
                        )
                    },
                )
        } else {
            let name = self
                .data
                .as_ref()
                .and_then(|data| data.teachers.iter().find(|item| item.id == recipient))
                .map_or_else(String::new, |item| item.name.clone());
            (name, String::new(), None)
        };
        self.reply_to = reply_id;
        let session = ui.global::<Session>();
        session.set_replying(reply);
        session.set_recipient(name.into());
        session.set_subject(subject.into());
        session.set_message(SharedString::default());
        session.set_detail_page("compose".into());
    }

    fn send_message(&mut self, ui: &App) {
        let session = ui.global::<Session>();
        let recipient = session.get_recipient();
        let subject = session.get_subject();
        let body = session.get_message();
        if recipient.is_empty() || subject.trim().is_empty() || body.trim().is_empty() {
            session.set_setup_error(t("compose-required"));
            return;
        }
        let author = self
            .identity()
            .map_or_else(String::new, |(_, student)| student.name.clone());
        let Some(data) = &mut self.data else { return };
        let id = self
            .reply_to
            .clone()
            .unwrap_or_else(|| format!("sent-{}", self.sent.len()));
        let message = Message {
            id: format!("outbox-{}", self.sent.len()),
            author,
            sent_at: mock::now(),
            body: body.to_string(),
            outgoing: true,
            attachments: Vec::new(),
        };
        if let Some(item) = data.discussions.iter_mut().find(|item| item.id == id) {
            item.messages.push(message.clone());
        } else {
            data.discussions.insert(
                0,
                Discussion {
                    id: id.clone(),
                    subject: subject.to_string(),
                    correspondent: recipient.to_string(),
                    unread: 0,
                    closed: false,
                    messages: vec![message.clone()],
                },
            );
        }
        self.sent.push(SentMessage {
            thread: id.clone(),
            subject: subject.to_string(),
            recipient: recipient.to_string(),
            message,
        });
        session.set_setup_error(SharedString::default());
        self.navigate(ui, "messages");
        self.open(ui, "messages", &id);
        self.snack(ui, t("message-sent"));
    }

    fn settings(&mut self, ui: &App, id: &str) {
        let session = ui.global::<Session>();
        match id {
            "accounts" => {
                self.account_management = true;
                session.set_sheet(view::accounts(self, true));
            }
            "motion" => self.appearance.reduced = !self.appearance.reduced,
            "biometric" => self.biometric = !self.biometric,
            "cache" => {
                self.data = None;
                self.refresh(ui);
                self.snack(ui, t("cache-cleared"));
            }
            _ => {
                if let Some(detail) = view::settings_detail(self, id) {
                    session.set_sheet(detail);
                }
            }
        }
        theme::apply(ui, self.services.as_ref(), &self.appearance);
    }

    fn detail_row(&mut self, ui: &App, id: &str) {
        let session = ui.global::<Session>();
        if id.starts_with("https://") {
            self.open_link(ui, id);
            return;
        }
        if let Some(option) = id
            .strip_prefix("vote-")
            .and_then(|number| number.parse::<usize>().ok())
        {
            if let Some(item) = self.data.as_mut().and_then(|data| {
                data.information
                    .iter_mut()
                    .find(|item| item.id == self.selection)
            }) {
                if let Some(survey) = &mut item.survey {
                    if option < survey.options.len() {
                        survey.response = Some(option);
                        self.votes.insert(item.id.clone(), option);
                        session.set_detail(view::article(item));
                        self.snack(ui, t("vote-saved"));
                    }
                }
            }
            return;
        }
        match id {
            "default-account" => self.default_account.clone_from(&self.account),
            "remove-account" => {
                self.temporary_account
                    .take_if(|item| item.id == self.account);
                self.removed.insert(self.account.clone());
                self.added.retain(|item| item.id != self.account);
                if let Some(data) = &mut self.data {
                    data.accounts.retain(|item| item.id != self.account);
                    self.account = data
                        .accounts
                        .first()
                        .map_or_else(String::new, |item| item.id.clone());
                    self.child.clear();
                }
                if self.account.is_empty() {
                    self.setup(ui, "welcome");
                }
                self.snack(ui, t("account-removed"));
            }
            _ => {}
        }
        if let Some((kind, value)) = id.split_once('/') {
            match kind {
                "account" => {
                    if self
                        .temporary_account
                        .as_ref()
                        .is_some_and(|item| item.id != value)
                    {
                        if let Some(temporary) = self.temporary_account.take() {
                            if let Some(data) = &mut self.data {
                                data.accounts.retain(|item| item.id != temporary.id);
                            }
                        }
                    }
                    self.account = value.into();
                    self.child.clear();
                }
                "child" => self.child = value.into(),
                "recipient" => {
                    if let Some(teacher) = self
                        .data
                        .as_ref()
                        .and_then(|data| data.teachers.iter().find(|teacher| teacher.id == value))
                    {
                        session.set_recipient(teacher.name.as_str().into());
                    }
                    session.set_sheet(Detail::default());
                    return;
                }
                "theme" => {
                    self.appearance.mode = ["system", "light", "dark"]
                        .iter()
                        .position(|key| *key == value)
                        .unwrap_or_default()
                }
                "seed" => {
                    self.appearance.seed =
                        ["seed-blue", "seed-green", "seed-purple", "seed-terracotta"]
                            .iter()
                            .position(|key| *key == value)
                }
                "interval" => {
                    if let Ok(interval) = value.parse() {
                        self.sync_interval = interval;
                        self.schedule_sync(ui);
                    }
                }
                "language" => self.set_locale(ui, value),
                "notifications" => {
                    if let Some(index) = [
                        "tab-homework",
                        "tab-grades",
                        "tab-messages",
                        "tab-news",
                        "tab-attendance",
                    ]
                    .iter()
                    .position(|key| *key == value)
                    {
                        self.notifications[index] = !self.notifications[index];
                    }
                }
                _ => {}
            }
            if let Some(detail) = view::settings_detail(self, kind) {
                session.set_sheet(detail);
            }
            theme::apply(ui, self.services.as_ref(), &self.appearance);
        }
        if session.get_sheet().kind == "account" {
            session.set_sheet(view::accounts(self, self.account_management));
        }
    }

    fn open_link(&mut self, ui: &App, url: &str) {
        if let Some(document) = self
            .data
            .as_ref()
            .and_then(|data| view::document(data, url))
        {
            let session = ui.global::<Session>();
            let sheet = session.get_sheet();
            if !sheet.kind.is_empty() {
                self.sheets.push(sheet);
            }
            session.set_sheet(document);
        } else if url.contains(".example/") {
            self.snack(ui, t("mock-document"));
        } else if !url.starts_with("https://") || self.services.open_url(url).is_err() {
            self.snack(ui, t("open-failed"));
        }
    }

    fn action(&mut self, ui: &App, action: &str, id: &str) {
        let session = ui.global::<Session>();
        match action {
            "drawer" => session.set_drawer(true),
            "account" => {
                self.account_management = false;
                session.set_drawer(false);
                session.set_sheet(view::accounts(self, false));
            }
            "dismiss" => session.set_snackbar(SharedString::default()),
            "setup" => self.setup(ui, id),
            "establishment" => {
                self.credentials.address = id.into();
                self.setup_method = "search".into();
                self.setup(ui, "space");
            }
            "space" => {
                self.credentials.parent = id == "parent";
                self.setup(ui, "credentials");
            }
            "submit-address" => {
                let text = self.credentials.address.trim();
                let valid = text.split_once("://").is_some_and(|(scheme, rest)| {
                    matches!(scheme, "http" | "https")
                        && !rest.chars().any(char::is_whitespace)
                        && rest.split('/').next().is_some_and(|host| {
                            host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
                        })
                });
                if valid {
                    self.setup_method = "address".into();
                    self.setup(ui, "space");
                } else {
                    session.set_setup_error(t("invalid-address"));
                }
            }
            "submit-qr" => {
                if self.qr_code.len() == 4 && self.qr_code.bytes().all(|byte| byte.is_ascii_digit())
                {
                    self.credentials.address = "https://jean-moulin.example/pronote/".into();
                    self.setup_method = "welcome".into();
                    self.setup(ui, "space");
                } else {
                    session.set_setup_error(t("invalid-code"));
                }
            }
            "connect" => self.connect(ui),
            "week-mode" => self.day_list = !self.day_list,
            "week-today" => {
                self.week = 0;
                self.day = 3;
            }
            "reset-filter" => {
                self.filter = 0;
                self.query.clear();
                self.report_period = 0;
            }
            "period" => {
                if let Some(index) = self
                    .data
                    .as_ref()
                    .and_then(|data| data.periods.iter().position(|period| period.id == id))
                {
                    if self.destination == "reports" {
                        self.report_period = index;
                    } else {
                        self.period = index;
                    }
                }
            }
            "lesson" | "homework" | "grade" => self.open(ui, action, id),
            "toggle-homework" => self.toggle_homework(ui, id),
            "row" => {
                let destination = self.destination.clone();
                match destination.as_str() {
                    "grades" => self.open(ui, "grade", id),
                    "teachers" => self.compose(ui, id, false),
                    "settings" => self.settings(ui, id),
                    "identity" if id == "copy" => {
                        if let Some((_, student)) = self.identity() {
                            ui.invoke_copy_link(student.ical_url.as_str().into());
                            self.snack(ui, t("calendar-copied"));
                        }
                    }
                    _ => self.open(ui, &destination, id),
                }
            }
            "compose" => self.compose(ui, "", false),
            "pick-recipient" => {
                if let Some(data) = &self.data {
                    session.set_sheet(Detail {
                        rows: view::list(
                            data.teachers
                                .iter()
                                .filter(|teacher| teacher.can_message)
                                .map(|teacher| {
                                    view::entry(
                                        &format!("recipient/{}", teacher.id),
                                        "person",
                                        &teacher.name,
                                        teacher
                                            .subjects
                                            .first()
                                            .map_or("", |subject| subject.name.as_str()),
                                    )
                                }),
                        ),
                        ..view::detail("picker", "people", t("choose-recipient"))
                    });
                }
            }
            "send" => self.send_message(ui),
            "open-link" => self.open_link(ui, id),
            "detail-row" => self.detail_row(ui, id),
            "detail-primary" => match id {
                "homework" => self.toggle_homework(ui, &self.selection.clone()),
                "account" => self.setup(ui, "welcome"),
                "thread" => self.compose(ui, "", true),
                "report" => self.download_report(ui),
                _ => {}
            },
            _ => {}
        }
        self.render(ui);
    }

    fn download_report(&self, ui: &App) {
        let report = self.data.as_ref().and_then(|data| {
            let period = data.periods.get(self.report_period)?;
            data.reports
                .iter()
                .find(|report| report.period_id == period.id && report.published.is_some())
        });
        let Some(report) = report else { return };
        let mut text = format!("{}\n\n{}\n", t("tab-reports"), report.comment);
        for subject in &report.subjects {
            use std::fmt::Write as _;
            let _ = writeln!(
                text,
                "\n{} · {}\n{} / 20 · {}\n{}",
                subject.subject.name,
                subject.teacher,
                strings::number(subject.average.student, 1),
                count("absent-hours", subject.absent_hours),
                subject.comment
            );
        }
        let dir = std::env::temp_dir();
        let path = dir.join(format!("rustnote-bulletin-{}.txt", report.period_id));
        match std::fs::write(&path, text) {
            Ok(()) => {
                let _ = self
                    .services
                    .open_url(&format!("file://{}", path.display()));
                self.snack(ui, t("report-saved"));
            }
            Err(_) => self.snack(ui, t("open-failed")),
        }
    }

    fn capture(&mut self, ui: &App, name: &str) {
        self.capturing = true;
        let provider = MockProvider::default();
        if self.data.is_none() {
            if let Ok(data) = self.runtime.block_on(SchoolData::load(&provider)) {
                self.accept_data(data);
            }
        }
        let session = ui.global::<Session>();
        self.generation += 1;
        self.sync_timer.stop();
        self.setup.clear();
        self.account = "student".into();
        self.child = "lea".into();
        self.week = 0;
        self.day = 3;
        self.day_list = false;
        self.period = 1;
        self.report_period = 0;
        self.freshness = Freshness::Fresh;
        session.set_loading(false);
        session.set_searching(false);
        session.set_error(SharedString::default());
        session.set_setup_error(SharedString::default());
        session.set_snackbar(SharedString::default());
        self.appearance.mode = if name == "home-dark" { 2 } else { 0 };
        let language = std::env::var("RUSTNOTE_LANG").unwrap_or_else(|_| "fr".into());
        self.set_locale(ui, if name == "home-en" { "en" } else { &language });
        theme::apply(ui, self.services.as_ref(), &self.appearance);
        let destination = match name {
            "timetable-day" | "timetable-empty" | "lesson-sheet" => "timetable",
            "homework-sheet" => "homework",
            "grade-detail" => "grades",
            "skill-sheet" => "skills",
            "report-detail" => "reports",
            "attendance-sheet" => "attendance",
            "thread" | "compose" => "messages",
            "article" => "news",
            _ if view::DESTINATIONS.iter().any(|(id, _)| *id == name) => name,
            _ => "home",
        };
        self.navigate(ui, destination);
        match name {
            "welcome" | "setup-address" | "setup-space" | "credentials" | "setup-success" => {
                self.setup(
                    ui,
                    match name {
                        "setup-address" => "address",
                        "setup-space" => "space",
                        "setup-success" => "success",
                        other => other,
                    },
                );
            }
            "setup-search" => {
                self.setup = "search".into();
                self.establishments = self
                    .runtime
                    .block_on(provider.establishments())
                    .map_or_else(|_| Vec::new(), |result| result.data);
                self.search_schools(ui);
            }
            "setup-scan" => {
                self.setup(ui, "welcome");
                self.setup(ui, "qr");
            }
            "setup-error" => {
                self.setup(ui, "credentials");
                session.set_setup_error(t("wrong-credentials"));
            }
            "loading" => session.set_loading(true),
            "error" => session.set_error(t("resource-unavailable")),
            "offline" => {
                self.freshness = Freshness::Stale {
                    fetched_at: mock::now() - chrono::Duration::minutes(42),
                }
            }
            "timetable-day" => self.day_list = true,
            "timetable-empty" => self.week = -2,
            "lesson-sheet" => self.open(ui, "lesson", "l0-3-1"),
            "homework-sheet" => self.open(ui, "homework", "h1"),
            "grade-detail" => self.open(ui, "grade", "p1/s0"),
            "skill-sheet" => self.open(ui, "skills", "s0"),
            "report-detail" => self.open(ui, "reports", "report"),
            "attendance-sheet" => self.open(ui, "attendance", "a1"),
            "thread" => self.open(ui, "messages", "thread-0"),
            "compose" => self.compose(ui, "t0", false),
            "article" => self.open(ui, "news", "news-0"),
            "drawer" => session.set_drawer(true),
            "account" => session.set_sheet(view::accounts(self, false)),
            "account-parent" => {
                self.account = "parent".into();
                session.set_sheet(view::accounts(self, false));
            }
            _ => {}
        }
        self.render(ui);
    }
}

fn error_text(error: ProviderError) -> SharedString {
    t(match error {
        ProviderError::Offline => "no-network",
        ProviderError::WrongCredentials => "wrong-credentials",
        ProviderError::Suspended => "suspended-address",
        ProviderError::Unavailable => "resource-unavailable",
    })
}

/// Wires the UI thread, starts the provider, and applies the system preferences.
pub fn boot(ui: &App) -> anyhow::Result<()> {
    let condition = match std::env::var("RUSTNOTE_MOCK").as_deref() {
        Ok("offline") => MockCondition::Stale,
        Ok("error") => MockCondition::Failed,
        _ => MockCondition::Connected,
    };
    boot_with_provider(ui, Arc::new(MockProvider(condition)))
}

/// Starts the app with an injected provider so the UI can use live records.
pub fn boot_with_provider(ui: &App, provider: Arc<dyn DataProvider>) -> anyhow::Result<()> {
    let backend = ui.global::<Backend>();
    if backend.get_initialized() {
        return Ok(());
    }
    let state = Rc::new(RefCell::new(State::new(provider)?));

    let language =
        std::env::var("RUSTNOTE_LANG").unwrap_or_else(|_| state.borrow().services.system_locale());
    ui.global::<Tr>()
        .on_get(|language, key| strings::lookup(&language, &key, &[]));
    state.borrow().set_locale(ui, &language);
    {
        let state = state.borrow();
        theme::apply(ui, state.services.as_ref(), &state.appearance);
    }
    macro_rules! callback {
        ($name:ident, [$($argument:ident),*], $body:expr) => {{
            let weak = ui.as_weak();
            let state = state.clone();
            backend.$name(move |$($argument),*| {
                if let Some(ui) = weak.upgrade() {
                    let mut state = state.borrow_mut();
                    ($body)(&mut state, &ui $(,$argument)*);
                }
            });
        }};
    }
    callback!(on_received, [], State::received);
    callback!(on_refresh, [], State::refresh);
    callback!(on_back, [], State::back);
    callback!(on_select, [index], |state: &mut State, ui, index: i32| {
        state.select(ui, index.max(0) as usize)
    });
    callback!(on_step, [offset], |state: &mut State, ui, offset: i32| {
        state.week = (state.week + offset).clamp(-130, 130);
        state.render(ui);
    });
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let timer = state.borrow().navigation.clone();
        backend.on_navigate(move |page| {
            let Some(ui) = weak.upgrade() else { return };
            let mut active = state.borrow_mut();
            if active.appearance.reduced || active.destination == page.as_str() {
                active.navigate(&ui, &page);
                return;
            }
            ui.global::<Session>().set_drawer(false);
            ui.global::<Session>().set_changing(true);
            let weak = weak.clone();
            let state = Rc::downgrade(&state);
            timer.start(
                TimerMode::SingleShot,
                Duration::from_millis(100),
                move || {
                    if let (Some(ui), Some(state)) = (weak.upgrade(), state.upgrade()) {
                        state.borrow_mut().navigate(&ui, &page);
                    }
                },
            );
        });
    }
    callback!(on_action, [action, id], {
        |state: &mut State, ui, action: SharedString, id: SharedString| {
            state.action(ui, &action, &id)
        }
    });
    callback!(on_edit, [key, value], {
        |state: &mut State, ui, key: SharedString, value: SharedString| state.edit(ui, &key, &value)
    });
    callback!(on_capture, [page], {
        |state: &mut State, ui, page: SharedString| state.capture(ui, &page)
    });
    backend.set_initialized(true);

    let mut state = state.borrow_mut();
    let demo = std::env::var("RUSTNOTE_START").is_ok_and(|value| value == "demo");
    state.setup = if demo { "" } else { "welcome" }.into();
    state.render(ui);
    state.refresh(ui);
    if demo {
        state.schedule_sync(ui);
    }
    Ok(())
}

/// Lists the destinations and transient states available to the headless renderer.
pub fn preview_pages() -> Vec<Shot> {
    [
        "home",
        "home-dark",
        "home-en",
        "drawer",
        "timetable",
        "timetable-day",
        "timetable-empty",
        "lesson-sheet",
        "homework",
        "homework-sheet",
        "grades",
        "grade-detail",
        "skills",
        "skill-sheet",
        "reports",
        "report-detail",
        "attendance",
        "attendance-sheet",
        "messages",
        "thread",
        "compose",
        "news",
        "article",
        "menus",
        "teachers",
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
    .map(Shot::new)
    .collect()
}

/// Switches the current window to the requested deterministic preview state.
pub fn prepare_preview(ui: &App, page: &str) {
    if let Err(error) = boot(ui) {
        log::error!("preview initialization failed: {error:#}");
        return;
    }
    ui.global::<Backend>().invoke_capture(page.into());
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::*;
    use crate::{
        preview::Headless,
        ui::{HomeData, PageData},
    };

    #[test]
    fn demo_loads_and_preserves_edits_across_refresh() {
        let headless = Headless::new(1.0).expect("start the test window");
        let ui = headless.ui();
        boot_with_provider(ui, Arc::new(MockProvider::default())).expect("start the mock provider");
        let backend = ui.global::<Backend>();
        let session = ui.global::<Session>();
        let dir = std::env::temp_dir().join(format!("rustnote-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the test capture directory");
        let mut frame = Shot::new("frame");
        frame.settle_ms = 16;
        headless
            .capture(&dir, &frame)
            .expect("size the software window");
        std::fs::remove_dir_all(&dir).expect("remove the test capture directory");

        backend.invoke_action("setup".into(), "demo".into());
        assert!(session.get_loading());
        for _ in 0..240 {
            headless.advance(16);
            if !session.get_loading() {
                break;
            }
        }
        assert!(!session.get_loading());
        assert!(session.get_error().is_empty());
        assert_eq!(session.get_name(), "Léa Martin");
        assert_eq!(ui.global::<HomeData>().get_lessons().row_count(), 5);

        backend.invoke_navigate("homework".into());
        headless.advance(160);
        assert_eq!(session.get_destination(), "homework");
        backend.invoke_action("row".into(), "h1".into());
        assert_eq!(session.get_sheet().kind, "homework");
        assert!(!session.get_sheet().checked);
        backend.invoke_action("detail-primary".into(), "homework".into());
        assert!(session.get_sheet().checked);
        backend.invoke_back();
        assert!(session.get_sheet().kind.is_empty());

        backend.invoke_refresh();
        assert!(session.get_loading());
        for _ in 0..240 {
            headless.advance(16);
            if !session.get_loading() {
                break;
            }
        }
        assert!(!session.get_loading());
        let row = ui
            .global::<PageData>()
            .get_rows()
            .iter()
            .find(|row| row.id == "h1")
            .expect("homework row");
        assert!(row.checked);

        backend.invoke_action("account".into(), "".into());
        backend.invoke_action("detail-row".into(), "account/parent".into());
        backend.invoke_action("detail-row".into(), "child/nina".into());
        assert_eq!(session.get_name(), "Nina Martin");
        backend.invoke_back();
        backend.invoke_navigate("settings".into());
        headless.advance(160);
        backend.invoke_action("row".into(), "language".into());
        backend.invoke_action("detail-row".into(), "language/en".into());
        assert_eq!(session.get_title(), "Settings");
        assert_eq!(ui.global::<Tr>().get_lang(), "en");
    }
}
