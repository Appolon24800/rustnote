use std::{
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    time::Instant,
};

use slint::{
    platform::{Key, PointerEventButton, WindowEvent, WindowEventDispatchResult},
    private_unstable_api::re_exports::{
        BuiltInMouseCursor, ItemRc, MouseCursorInner, TextInput, TouchArea, WindowInner,
    },
    LogicalPosition, LogicalSize, Model, Window,
};
use tokio::sync::Notify;

use crate::preview::Headless;

use super::*;

static LOCALE: Mutex<()> = Mutex::new(());

struct TestProvider {
    mock: MockProvider,
    url: String,
    http_completed: Arc<AtomicBool>,
    /// The motion preference the saved startup record holds.
    reduced_motion: bool,
    slow_reads: AtomicUsize,
    ended_reads: AtomicUsize,
    block_reads: Notify,
    write_mode: AtomicUsize,
    writes_started: AtomicUsize,
    block_write: Notify,
    fail_news: AtomicBool,
    offline_news: AtomicBool,
    detail_mode: AtomicUsize,
    details_started: AtomicUsize,
    details_ended: AtomicUsize,
}

struct EndRead<'a>(&'a AtomicUsize);

impl Drop for EndRead<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl TestProvider {
    fn new(url: String, reduced_motion: bool) -> Self {
        Self {
            mock: MockProvider::default(),
            url,
            http_completed: Arc::new(AtomicBool::new(false)),
            reduced_motion,
            slow_reads: AtomicUsize::new(0),
            ended_reads: AtomicUsize::new(0),
            block_reads: Notify::new(),
            write_mode: AtomicUsize::new(0),
            writes_started: AtomicUsize::new(0),
            block_write: Notify::new(),
            fail_news: AtomicBool::new(false),
            offline_news: AtomicBool::new(false),
            detail_mode: AtomicUsize::new(0),
            details_started: AtomicUsize::new(0),
            details_ended: AtomicUsize::new(0),
        }
    }
}

impl DataProvider for TestProvider {
    fn accounts(&self) -> Request<'_, Resource<Vec<ClientInfo>>> {
        Box::pin(async {
            let mut roster = mock::roster();
            roster[1].children[0].access.tabs.remove("skills");
            Ok(Resource::fresh(roster))
        })
    }

    fn startup(&self) -> Request<'_, Startup> {
        Box::pin(async {
            Ok(Startup {
                account: Some("parent".into()),
                child: Some("lea".into()),
                language: Some("fr".into()),
                reduced_motion: self.reduced_motion,
                ..Startup::default()
            })
        })
    }

    fn school_now(&self, _: Option<&Scope>) -> NaiveDateTime {
        mock::now()
    }

    fn reads_detail(&self, resource: DetailResource) -> bool {
        resource == DetailResource::Lesson && self.detail_mode.load(Ordering::SeqCst) != 0
    }

    fn read(
        &self,
        scope: Scope,
        key: ReadKey,
        mode: ReadMode,
    ) -> Request<'_, Resource<SchoolResource>> {
        Box::pin(async move {
            if let ReadKey::Detail(DetailKey::Lesson(id)) = &key {
                if mode == ReadMode::CacheOnly {
                    return Err(ProviderError::CacheMiss);
                }
                let _finished = EndRead(&self.details_ended);
                self.details_started.fetch_add(1, Ordering::SeqCst);
                if self.detail_mode.load(Ordering::SeqCst) == 3 {
                    std::future::pending::<()>().await;
                }
                let lesson_id = if self.detail_mode.load(Ordering::SeqCst) == 1 {
                    "unrequested-lesson".into()
                } else {
                    id.clone()
                };
                return Ok(Resource::fresh(SchoolResource::LessonContent(
                    LessonContent {
                        lesson_id,
                        content: "Loaded separately".into(),
                        attachments: Vec::new(),
                    },
                )));
            }
            if key == ReadKey::News && self.offline_news.load(Ordering::SeqCst) {
                if mode != ReadMode::CacheOnly {
                    return Err(ProviderError::Offline);
                }
                return Ok(Resource {
                    data: SchoolResource::News(mock::snapshot(&scope).information),
                    freshness: Freshness::Cached {
                        fetched_at: chrono::Utc::now() - chrono::Duration::minutes(12),
                    },
                });
            }
            if mode != ReadMode::CacheOnly {
                if key == ReadKey::Messages && !self.http_completed.load(Ordering::SeqCst) {
                    let result = reqwest::Client::builder()
                        .no_proxy()
                        .build()
                        .unwrap()
                        .get(&self.url)
                        .send()
                        .await
                        .map_err(|_| ProviderError::Offline)?
                        .text()
                        .await
                        .map_err(|_| ProviderError::Unavailable)?;
                    assert_eq!(result, "rustnote");
                    self.http_completed.store(true, Ordering::SeqCst);
                }
                if key == ReadKey::News && self.fail_news.load(Ordering::SeqCst) {
                    panic!("simulated provider task failure");
                }
                if matches!(key, ReadKey::Homework { .. })
                    && ((mode == ReadMode::Force && scope.account == "student")
                        || (scope.account == "parent" && scope.child == "lea"))
                {
                    let _completion = EndRead(&self.ended_reads);
                    self.slow_reads.fetch_add(1, Ordering::SeqCst);
                    self.block_reads.notified().await;
                }
            }
            self.mock.read(scope, key, mode).await
        })
    }

    fn write(&self, scope: Scope, mutation: Mutation) -> Request<'_, WriteOutcome> {
        Box::pin(async move {
            let mode = self.write_mode.load(Ordering::SeqCst);
            self.writes_started.fetch_add(1, Ordering::SeqCst);
            self.block_write.notified().await;
            match mode {
                1 => Ok(WriteOutcome::Failed(ProviderError::Offline)),
                2 => Ok(WriteOutcome::Uncertain),
                _ => self.mock.write(scope, mutation).await,
            }
        })
    }
}

fn until(headless: &Headless, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() && Instant::now() < deadline {
        headless.flush_events();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(condition(), "UI condition did not settle");
}

fn visible_item_position(window: &Window, matches: fn(&ItemRc) -> bool) -> LogicalPosition {
    fn find(item: ItemRc, matches: fn(&ItemRc) -> bool) -> Option<ItemRc> {
        if matches(&item) && item.is_visible() {
            return Some(item);
        }
        std::iter::successors(item.first_child(), ItemRc::next_sibling)
            .find_map(|child| find(child, matches))
    }
    let root = ItemRc::new_root(WindowInner::from_pub(window).component());
    let item = find(root, matches).expect("the control should be visible");
    let point = item.map_to_window(item.geometry().center());
    LogicalPosition::new(point.x, point.y)
}

fn drag_sheet(headless: &Headless, distance: f32) {
    let window = headless.ui().window();
    let mut position = visible_item_position(window, |item| {
        item.downcast::<TouchArea>().is_some_and(|area| {
            matches!(
                area.as_pin_ref().mouse_cursor(),
                MouseCursorInner::BuiltIn(BuiltInMouseCursor::Grab)
            )
        })
    });
    window.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    for _ in 0..4 {
        position.y += distance / 4.0;
        window.dispatch_event(WindowEvent::PointerMoved { position });
        headless.advance(16);
    }
    window.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
}

fn loopback() -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            client.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        assert!(request.starts_with(b"GET /injected HTTP/1.1\r\n"));
        client
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nrustnote")
            .unwrap();
    });
    (format!("http://{addr}/injected"), server)
}

/// Platform services of the window scenarios. A controller takes its
/// services from the process-wide registry, so the window scenario installs
/// these there before its first controller starts: every controller of the
/// test binary then runs over them.
pub(in crate::app) struct PlatformServices {
    /// Addresses the controller asked another app to open.
    urls: Mutex<Vec<String>>,
    /// Whether the platform refuses an address, as a system without an app
    /// for it does.
    url_refused: AtomicBool,
    /// The downloads the controller asked the platform to open, each with
    /// the type it gave.
    opened_files: Mutex<Vec<(PathBuf, String)>>,
    /// Whether no installed application opens a file the platform is asked
    /// to open.
    no_app: AtomicBool,
    /// The downloads the controller asked the platform to share, each with
    /// the type it gave.
    shared_files: Mutex<Vec<(PathBuf, String)>>,
    /// Whether the platform refuses to share a file.
    share_refused: AtomicBool,
    /// What the system answers about motion: whether it removes its
    /// animations and how long a snackbar stays.
    reduced_motion: AtomicBool,
    snackbar_timeout_ms: AtomicU64,
    /// The handler of the controller that started last.
    motion_handler: Mutex<Option<platform::MotionChangeHandler>>,
}

impl Default for PlatformServices {
    fn default() -> Self {
        Self {
            urls: Mutex::new(Vec::new()),
            url_refused: AtomicBool::new(false),
            opened_files: Mutex::new(Vec::new()),
            no_app: AtomicBool::new(false),
            shared_files: Mutex::new(Vec::new()),
            share_refused: AtomicBool::new(false),
            reduced_motion: AtomicBool::new(false),
            snackbar_timeout_ms: AtomicU64::new(4_000),
            motion_handler: Mutex::new(None),
        }
    }
}

impl PlatformServices {
    /// Installs the services for the process. Fails when a controller
    /// started before, over the services of the desktop.
    fn install(self: Arc<Self>) -> Arc<Self> {
        let installed: Arc<dyn Services> = self.clone();
        platform::init(installed.clone());
        assert!(
            Arc::ptr_eq(&platform::services(), &installed),
            "the platform services are installed before the first controller"
        );
        self
    }

    /// The system changed its motion setting or its recommended timeout.
    fn motion_setting_changed(&self) {
        self.motion_handler
            .lock()
            .unwrap()
            .as_ref()
            .expect("the controller watches the motion settings")();
    }

    /// Addresses the controller asked another app to open.
    pub(in crate::app) fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap().clone()
    }

    fn opened_files(&self) -> Vec<(PathBuf, String)> {
        self.opened_files.lock().unwrap().clone()
    }

    fn shared_files(&self) -> Vec<(PathBuf, String)> {
        self.shared_files.lock().unwrap().clone()
    }
}

impl Services for PlatformServices {
    fn secret_store(&self) -> Arc<dyn pronote_store::SecretStore> {
        Arc::new(pronote_store::MemorySecretStore::default())
    }

    fn cache(&self) -> Result<Arc<dyn pronote_store::Cache>, pronote_store::StoreError> {
        Ok(Arc::new(pronote_store::SqliteCache::in_memory().map_err(
            |error| pronote_store::StoreError::Unavailable(error.to_string()),
        )?))
    }

    fn notify(&self, _notification: platform::Notification) -> platform::ServiceResult {
        Ok(())
    }

    fn open_url(&self, url: &str) -> platform::ServiceResult {
        self.urls.lock().unwrap().push(url.to_owned());
        if self.url_refused.load(Ordering::SeqCst) {
            Err("fixture: no app takes this address".to_owned())
        } else {
            Ok(())
        }
    }

    fn open_file(&self, path: &Path, mime_type: &str) -> platform::ServiceResult {
        self.opened_files
            .lock()
            .unwrap()
            .push((path.to_owned(), mime_type.to_owned()));
        if self.no_app.load(Ordering::SeqCst) {
            // How the Android platform words it.
            Err(format!("no app can open a {mime_type} file"))
        } else {
            Ok(())
        }
    }

    fn share_file(&self, path: &Path, mime_type: &str) -> platform::ServiceResult {
        self.shared_files
            .lock()
            .unwrap()
            .push((path.to_owned(), mime_type.to_owned()));
        if self.share_refused.load(Ordering::SeqCst) {
            Err("fixture: the share sheet could not open".to_owned())
        } else {
            Ok(())
        }
    }

    fn share_text(&self, _text: &str) -> platform::ServiceResult {
        Ok(())
    }

    fn set_badge(&self, _count: u32) -> platform::ServiceResult {
        Ok(())
    }

    fn accent_color_argb(&self) -> Option<u32> {
        None
    }

    fn is_dark_mode(&self) -> bool {
        std::env::var("RUSTNOTE_DARK").is_ok_and(|value| value != "0")
    }

    fn system_locale(&self) -> String {
        "fr".into()
    }

    fn app_version(&self) -> String {
        "fixture".into()
    }

    fn reduced_motion(&self) -> bool {
        self.reduced_motion.load(Ordering::SeqCst)
    }

    fn snackbar_timeout_ms(&self) -> u64 {
        self.snackbar_timeout_ms.load(Ordering::SeqCst)
    }

    fn on_motion_setting_changed(&self, handler: platform::MotionChangeHandler) {
        *self.motion_handler.lock().unwrap() = Some(handler);
    }
}

/// The removal of an account asks for its confirmation first, in production
/// as in the fictional data. The confirmation is not given here.
fn removing_an_account_asks_for_its_confirmation() {
    let ui = App::new().unwrap();
    let backend = ui.global::<Backend>();
    let session = ui.global::<Session>();
    boot_with_provider(&ui, Arc::new(TestProvider::new(String::new(), false))).unwrap();

    backend.invoke_finish_navigation("settings".into());
    backend.invoke_action("row".into(), "accounts".into());
    assert!(session.get_sheet_open());
    backend.invoke_action("detail-row".into(), "remove-account".into());
    assert!(session.get_sheet_open());
    assert_eq!(session.get_sheet().title, t("remove-account"));
    assert_eq!(session.get_sheet().body, t("confirm-remove-account"));

    // Leave the two sheets without removing anything.
    assert!(backend.invoke_back());
    assert!(backend.invoke_back());
    assert!(!session.get_sheet_open());
}

/// The motion setting and the snackbar timeout of the system reach the
/// interface at its start and at each of their changes, beside the motion
/// preference the user saved.
fn system_motion_and_timeout_reach_the_interface(headless: &Headless, platform: &PlatformServices) {
    let ui = App::new().unwrap();
    let backend = ui.global::<Backend>();
    let session = ui.global::<Session>();
    let motion = || ui.global::<crate::ui::Motion>().get_reduced();
    let snackbar = || session.get_snackbar();
    let show_snackbar = || {
        backend.invoke_action("open-link".into(), "https://example.invalid/a.pdf".into());
        assert_eq!(snackbar(), t("open-failed"));
    };
    platform.reduced_motion.store(true, Ordering::SeqCst);
    platform.snackbar_timeout_ms.store(4_000, Ordering::SeqCst);
    platform.url_refused.store(true, Ordering::SeqCst);
    // The saved preference of the user asks for motion: only the system
    // setting can reduce it.
    boot_with_provider(&ui, Arc::new(TestProvider::new(String::new(), false))).unwrap();
    // The student's home page reads end on their own.
    deliver_notification(
        &ui,
        &NotificationTarget {
            scope: Scope {
                account: "student".into(),
                child: "lea".into(),
            },
            route: SchoolRoute::Home,
        },
    )
    .unwrap();
    let home = ui.global::<HomeData>();
    until(headless, || {
        !session.get_loading() && !session.get_refreshing() && home.get_lessons().row_count() == 5
    });
    assert!(motion(), "the start reads the motion setting of the system");

    // A recommendation under eight seconds is not followed: a snackbar stays
    // long enough to read the line and reach its action.
    show_snackbar();
    assert_eq!(
        platform.urls().last().unwrap(),
        "https://example.invalid/a.pdf"
    );
    headless.advance(7_500);
    assert_eq!(snackbar(), t("open-failed"));
    headless.advance(1_000);
    assert!(snackbar().is_empty());

    // A change of the system settings reaches the interface that runs, and
    // a recommendation above eight seconds is the time the snackbar stays.
    platform.reduced_motion.store(false, Ordering::SeqCst);
    platform.snackbar_timeout_ms.store(9_000, Ordering::SeqCst);
    platform.motion_setting_changed();
    assert!(!motion());
    show_snackbar();
    headless.advance(8_500);
    assert_eq!(
        snackbar(),
        t("open-failed"),
        "a recommendation above eight seconds is followed"
    );
    // A snackbar that is up when the time changes stays for the new time,
    // counted from the change.
    platform.snackbar_timeout_ms.store(6_000, Ordering::SeqCst);
    platform.motion_setting_changed();
    headless.advance(7_500);
    assert_eq!(snackbar(), t("open-failed"));
    headless.advance(1_000);
    assert!(snackbar().is_empty());

    // The preference of the user reduces the motion on its own, and the
    // system setting does not take that choice away.
    backend.invoke_finish_navigation("settings".into());
    backend.invoke_action("row".into(), "motion".into());
    assert!(motion());
    platform.reduced_motion.store(true, Ordering::SeqCst);
    platform.motion_setting_changed();
    assert!(motion());
    backend.invoke_action("row".into(), "motion".into());
    assert!(motion(), "the system alone reduces the motion again");
    // The services are those of the whole process: leave them as they were.
    platform.reduced_motion.store(false, Ordering::SeqCst);
    platform.snackbar_timeout_ms.store(4_000, Ordering::SeqCst);
    platform.url_refused.store(false, Ordering::SeqCst);
    platform.motion_setting_changed();
    assert!(!motion());
}

#[test]
fn injected_controller_keeps_school_scopes_and_terminal_outcomes_separate() {
    let _locale = LOCALE.lock().unwrap();
    // Slint installs one process-wide event-loop proxy. All window scenarios
    // share this controller; the other tests are independent model checks.
    // The platform services are process-wide as well: installed here before
    // the first controller starts, every controller of the test binary runs
    // over them.
    let platform = Arc::new(PlatformServices::default()).install();
    let (url, server) = loopback();
    let provider = Arc::new(TestProvider::new(url, true));
    let headless = Headless::new(1.0).unwrap();
    let ui = headless.ui();
    ui.window().set_size(LogicalSize::new(412.0, 915.0));
    boot_with_provider(ui, provider.clone()).unwrap();
    let backend = ui.global::<Backend>();
    let cold_target = NotificationTarget {
        scope: Scope {
            account: "student".into(),
            child: "lea".into(),
        },
        route: SchoolRoute::Home,
    };
    deliver_notification(ui, &cold_target).unwrap();
    let session = ui.global::<Session>();
    let home = ui.global::<HomeData>();
    let page = ui.global::<PageData>();
    let act = |action: &str, id: &str| backend.invoke_action(action.into(), id.into());
    let loaded = || !session.get_loading() && !session.get_refreshing();
    let homework_title = || {
        page.get_rows()
            .iter()
            .find(|row| row.id == "h1")
            .map(|row| row.title)
    };

    until(&headless, || {
        loaded()
            && home.get_lessons().row_count() == 5
            && provider.http_completed.load(Ordering::SeqCst)
    });
    assert_eq!(session.get_name(), "Léa Martin");
    assert_eq!(
        ui.global::<crate::ui::Scheme>().get_dark(),
        platform.is_dark_mode()
    );
    server.join().unwrap();

    backend.invoke_navigate("homework".into());
    until(&headless, || loaded() && homework_title().is_some());
    assert_eq!(
        homework_title().unwrap(),
        "Exercices sur les fonctions affines"
    );
    // Count which rows Slint reads, independent of the test machine's speed.
    {
        use slint::{ModelExt, ModelRc};
        use std::{cell::Cell, rc::Rc};

        let original = page.get_rows();
        let sample = original.row_data(0).unwrap();
        let furthest = Rc::new(Cell::new(-1));
        let seen = furthest.clone();
        page.set_rows(ModelRc::new(500usize.map(move |index| {
            seen.set(seen.get().max(index));
            sample.clone()
        })));
        headless.advance(32);
        assert!(
            (0..50).contains(&furthest.get()),
            "last row read was {}",
            furthest.get()
        );
        ui.window().dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(200.0, 500.0),
            delta_x: 0.0,
            delta_y: -180.0,
        });
        headless.advance(160);
        assert!(session.get_scrolled());
        session.set_return_to_top(session.get_return_to_top() + 1);
        headless.advance(48);
        assert!(!session.get_scrolled());
        page.set_rows(original);
        headless.advance(32);
    }
    act("toggle-search", "");
    headless.advance(32);
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "x".into() });
    assert_eq!(session.get_query(), "x");
    assert!(backend.invoke_back());
    assert_eq!(session.get_destination(), "homework");
    assert!(!session.get_search_open() && session.get_query().is_empty());
    // A search keeps the records it matches on text their rows do not show.
    let ids = || -> Vec<String> { page.get_rows().iter().map(|row| row.id.into()).collect() };
    for (destination, query, expected) in [
        ("homework", "point d'intersection", "h1"),
        ("documents", "calendrier.pdf", "document-0"),
        ("digital-textbooks", "ressource numérique", "textbook-0"),
        ("pedagogical-forums", "ortega", "forum-0"),
    ] {
        backend.invoke_navigate(destination.into());
        until(&headless, || loaded() && page.get_rows().row_count() > 0);
        act("toggle-search", "");
        backend.invoke_edit("query".into(), query.into());
        assert_eq!(ids(), [expected], "{destination}");
        assert!(backend.invoke_back());
    }
    // The week arrows move every page that shows them.
    for destination in ["contents-resources", "my-meetings"] {
        backend.invoke_navigate(destination.into());
        until(&headless, loaded);
        let week = page.get_week_range();
        assert!(!week.is_empty());
        backend.invoke_step(1);
        assert_ne!(page.get_week_range(), week, "{destination}");
        backend.invoke_step(-1);
        assert_eq!(page.get_week_range(), week, "{destination}");
    }
    backend.invoke_navigate("homework".into());
    until(&headless, || loaded() && homework_title().is_some());
    act("row", "h1");
    headless.advance(48);
    drag_sheet(&headless, 24.0);
    assert!(session.get_sheet_open());
    drag_sheet(&headless, 112.0);
    assert!(!session.get_sheet_open());
    act("row", "h1");
    assert!(!session.get_sheet().checked);
    let rows = page.get_rows();
    act("detail-primary", "homework");
    assert!(session.get_sheet().pending && session.get_sheet().checked);
    assert!(page.get_rows() == rows);
    assert!(rows.iter().find(|row| row.id == "h1").unwrap().pending);
    assert!(session.get_snackbar().is_empty());
    until(&headless, || {
        provider.writes_started.load(Ordering::SeqCst) == 1
    });
    provider.block_write.notify_one();
    until(&headless, || !session.get_sheet().pending);
    assert!(session.get_sheet().checked);
    assert_eq!(session.get_snackbar(), t("homework-done"));
    until(&headless, || {
        provider.slow_reads.load(Ordering::SeqCst) == 1
    });

    provider.write_mode.store(1, Ordering::SeqCst);
    act("dismiss", "");
    act("detail-primary", "homework");
    assert!(session.get_sheet().pending && !session.get_sheet().checked);
    until(&headless, || {
        provider.writes_started.load(Ordering::SeqCst) == 2
    });
    provider.block_write.notify_one();
    until(&headless, || !session.get_sheet().pending);
    assert!(session.get_sheet().checked);
    assert_eq!(session.get_snackbar(), t("no-network"));

    // Queue another write before changing both account and child. An overlapping
    // request and a write may finish but must never update the new selection.
    provider.write_mode.store(0, Ordering::SeqCst);
    act("detail-primary", "homework");
    until(&headless, || {
        provider.writes_started.load(Ordering::SeqCst) == 3
    });
    act("account", "");
    act("detail-row", "account/parent");
    assert!(session.get_name().is_empty());
    assert!(session.get_child_required());
    assert!(home.get_lessons().row_count() == 0 && page.get_rows().row_count() == 0);
    act("detail-row", "child/lea");
    until(&headless, || {
        provider.slow_reads.load(Ordering::SeqCst) >= 2
    });
    assert_eq!(session.get_name(), "Léa Martin");
    until(&headless, || home.get_lessons().row_count() == 1);
    assert_eq!(
        home.get_lessons().row_data(0).unwrap().subtitle,
        "B204 · Mme Ortega"
    );
    act("account", "");
    act("detail-row", "child/nina");
    provider.block_reads.notify_waiters();
    provider.block_write.notify_one();
    until(&headless, || {
        loaded() && provider.ended_reads.load(Ordering::SeqCst) >= 2
    });
    assert_eq!(session.get_name(), "Nina Martin");
    assert_eq!(
        home.get_lessons().row_data(0).unwrap().subtitle,
        "B204 · M. Diallo"
    );
    backend.invoke_navigate("homework".into());
    until(&headless, || loaded() && homework_title().is_some());
    assert_eq!(homework_title().unwrap(), "Règlement du tournoi");
    assert!(
        !page
            .get_rows()
            .iter()
            .find(|row| row.id == "h1")
            .unwrap()
            .checked
    );
    assert!(session.get_snackbar().is_empty());
    deliver_notification(
        ui,
        &NotificationTarget {
            scope: Scope {
                account: "student".into(),
                child: "unknown".into(),
            },
            route: SchoolRoute::Homework(Some("h1".into())),
        },
    )
    .unwrap();
    assert_eq!(session.get_name(), "Nina Martin");
    assert_eq!(homework_title().unwrap(), "Règlement du tournoi");
    deliver_notification(
        ui,
        &NotificationTarget {
            scope: Scope {
                account: "parent".into(),
                child: "lea".into(),
            },
            route: SchoolRoute::Skills(None),
        },
    )
    .unwrap();
    assert_eq!(session.get_name(), "Nina Martin");
    assert_eq!(session.get_destination(), "homework");

    // The failed task returns a terminal error even when it panics on the
    // worker. The page keeps what it read while the home page was shown, and
    // states the failure above it with the retry.
    provider.fail_news.store(true, Ordering::SeqCst);
    backend.invoke_navigate("news".into());
    until(&headless, || {
        loaded() && !session.get_resource_issue().is_empty()
    });
    assert!(session.get_error().is_empty());
    assert!(session.get_can_retry());
    provider.fail_news.store(false, Ordering::SeqCst);
    backend.invoke_retry();
    until(&headless, || {
        loaded() && session.get_resource_issue().is_empty()
    });

    backend.invoke_navigate("timetable".into());
    until(&headless, || {
        loaded() && ui.global::<WeekData>().get_slots().row_count() == 1
    });
    act("lesson", "l0-0-0");
    let original = session.get_sheet().summary;
    act("detail-row", "language/en");
    assert_eq!(ui.global::<Tr>().get_lang(), "en");
    assert_eq!(session.get_sheet().kind, DetailKind::Lesson);
    assert_ne!(session.get_sheet().summary, original);
    assert!(session.get_sheet().summary.contains("Thursday"));
    assert!(backend.invoke_back());

    let target = NotificationTarget {
        scope: Scope {
            account: "student".into(),
            child: "lea".into(),
        },
        route: SchoolRoute::Messages(Some("thread-0".into())),
    };
    deliver_notification(ui, &target).unwrap();
    until(&headless, || {
        loaded() && session.get_detail_page() == DetailKind::Thread
    });
    assert_eq!(session.get_name(), "Léa Martin");
    assert_eq!(
        session.get_detail().title,
        "Préparation du conseil de classe"
    );
    act("detail-primary", "thread");
    assert_eq!(session.get_detail_page(), DetailKind::Compose);
    headless.advance(32);
    let position = visible_item_position(ui.window(), |item| {
        item.downcast::<TextInput>()
            .is_some_and(|input| !input.as_pin_ref().single_line())
    });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "x".into() });
    assert_eq!(
        session.get_message(),
        "x",
        "a real pointer and key event must focus and edit the field"
    );
    let outcome = ui
        .window()
        .dispatch_event_with_result(WindowEvent::KeyPressed {
            text: Key::Back.into(),
        })
        .unwrap();
    assert_eq!(outcome, WindowEventDispatchResult::Accepted);
    assert_eq!(
        session.get_detail_page(),
        DetailKind::Thread,
        "Back should reopen the reply's source"
    );
    assert!(backend.invoke_back());
    assert!(backend.invoke_back());
    assert_eq!(session.get_destination(), "home");
    assert!(page.get_search_hint().is_empty());
    let root_back = ui
        .window()
        .dispatch_event_with_result(WindowEvent::KeyPressed {
            text: Key::Back.into(),
        })
        .unwrap();
    assert_eq!(root_back, WindowEventDispatchResult::Rejected);

    deliver_notification(ui, &target).unwrap();
    until(&headless, || {
        loaded() && session.get_detail_page() == DetailKind::Thread
    });
    act("detail-primary", "thread");
    backend.invoke_edit("message".into(), "Please confirm the date.".into());
    provider.write_mode.store(2, Ordering::SeqCst);
    act("send", "");
    assert!(session.get_sending());
    until(&headless, || {
        provider.writes_started.load(Ordering::SeqCst) == 4
    });
    provider.block_write.notify_one();
    until(&headless, || !session.get_sending());
    assert!(session.get_send_uncertain());
    assert_eq!(session.get_compose_error(), t("send-uncertain"));
    assert_eq!(session.get_message(), "Please confirm the date.");
    act("send", "");
    assert!(!session.get_sending());
    assert_eq!(provider.writes_started.load(Ordering::SeqCst), 4);

    provider.offline_news.store(true, Ordering::SeqCst);
    backend.invoke_navigate("news".into());
    until(&headless, || loaded() && !session.get_offline().is_empty());
    assert!(page.get_rows().row_count() > 0);
    assert!(session.get_cache_age().contains("12"));
    assert!(session.get_resource_issue().is_empty());
    provider.offline_news.store(false, Ordering::SeqCst);
    backend.invoke_retry();
    assert!(session.get_refreshing());
    assert!(page.get_rows().row_count() > 0);
    until(&headless, || loaded() && session.get_offline().is_empty());
    assert!(session.get_cache_age().is_empty());

    provider.detail_mode.store(1, Ordering::SeqCst);
    backend.invoke_navigate("timetable".into());
    until(&headless, || {
        loaded() && ui.global::<WeekData>().get_slots().row_count() > 5
    });
    act("lesson", "l0-3-1");
    until(&headless, || session.get_sheet().retry);
    assert_ne!(session.get_sheet().body, "Loaded separately");
    assert!(!session.get_sheet().loading);
    provider.detail_mode.store(2, Ordering::SeqCst);
    act("retry-detail", "");
    until(&headless, || {
        session.get_sheet().body == "Loaded separately"
    });
    assert!(!session.get_sheet().retry);
    assert!(backend.invoke_back());

    provider.detail_mode.store(3, Ordering::SeqCst);
    act("lesson", "l0-3-1");
    until(&headless, || {
        provider.details_started.load(Ordering::SeqCst) == 3
    });
    assert!(session.get_sheet().loading);
    let sheet_back = ui
        .window()
        .dispatch_event_with_result(WindowEvent::KeyPressed {
            text: Key::Back.into(),
        })
        .unwrap();
    assert_eq!(sheet_back, WindowEventDispatchResult::Accepted);
    until(&headless, || {
        provider.details_ended.load(Ordering::SeqCst) == 3
    });
    assert!(!session.get_sheet_open());

    backend.invoke_navigate("grades".into());
    until(&headless, || {
        loaded() && page.get_periods().row_count() == 3 && page.get_rows().row_count() > 0
    });
    for term in ["p0", "p1", "p0"] {
        act("period", term);
        until(&headless, || {
            loaded()
                && page
                    .get_rows()
                    .iter()
                    .any(|row| row.id == format!("{term}/s0"))
        });
    }
    act("row", "p0/s0");
    let mark = session.get_detail().rows.row_data(0).unwrap();
    act("detail-row", &mark.id);
    assert_eq!(session.get_sheet().title, mark.title);
    assert_eq!(session.get_sheet().summary, mark.value);
    assert!(backend.invoke_back());
    assert_eq!(session.get_detail_page(), DetailKind::Grade);
    assert!(backend.invoke_back());
    backend.invoke_select(1);
    let recent = page.get_rows().row_data(0).unwrap();
    act("row", &recent.id);
    assert_eq!(session.get_sheet().title, recent.title);
    assert_eq!(session.get_detail_page(), DetailKind::None);
    assert!(backend.invoke_back());

    backend.invoke_navigate("home".into());
    until(&headless, loaded);
    let tomorrow = mock::today() + Days::new(1);
    act("show-day", &tomorrow.to_string());
    until(&headless, || {
        loaded() && session.get_destination() == "timetable"
    });
    assert_eq!(
        ui.global::<WeekData>().get_selected_date(),
        strings::full_date(tomorrow)
    );

    // Reuse Slint's process-wide event proxy for the production controller.
    live::tests::production_boot_replays_scoped_demo_records(&headless);
    live::tests::production_student_records_writes_and_routes(&headless, &platform);
    live::tests::production_survey_shows_its_question_and_takes_an_answer(&headless);
    live::tests::production_thread_is_marked_read_and_answered(&headless);
    live::tests::production_portal_sign_in_enrolls_and_reopens_by_token(&headless);
    live::tests::production_portal_reports_each_outcome_on_its_screen(&headless);
    live::tests::production_sign_in_that_ends_late_keeps_the_list_current(&headless);
    system_motion_and_timeout_reach_the_interface(&headless, &platform);
    removing_an_account_asks_for_its_confirmation();
}

#[test]
fn downloads_are_typed_by_the_extension_of_their_name() {
    use super::actions::mime_type;
    for (name, kind) in [
        ("bulletin.pdf", "application/pdf"),
        ("notes.txt", "text/plain"),
        ("data.csv", "text/csv"),
        ("page.html", "text/html"),
        ("page.htm", "text/html"),
        ("photo.jpg", "image/jpeg"),
        ("photo.jpeg", "image/jpeg"),
        ("diagram.png", "image/png"),
        ("animation.gif", "image/gif"),
        ("drawing.webp", "image/webp"),
        ("scan.bmp", "image/bmp"),
        ("logo.svg", "image/svg+xml"),
        ("letter.doc", "application/msword"),
        (
            "letter.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        ("table.xls", "application/vnd.ms-excel"),
        (
            "table.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        ("slides.ppt", "application/vnd.ms-powerpoint"),
        (
            "slides.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("letter.odt", "application/vnd.oasis.opendocument.text"),
        (
            "table.ods",
            "application/vnd.oasis.opendocument.spreadsheet",
        ),
        (
            "slides.odp",
            "application/vnd.oasis.opendocument.presentation",
        ),
        ("letter.rtf", "application/rtf"),
        ("archive.zip", "application/zip"),
        ("lesson.mp3", "audio/mpeg"),
        ("film.mp4", "video/mp4"),
        ("song.m4a", "audio/mp4"),
        ("song.ogg", "audio/ogg"),
        ("song.wav", "audio/x-wav"),
        ("data.json", "application/json"),
        ("data.xml", "application/xml"),
        // The case of the extension does not matter, and the dot of a
        // directory is not the one of the extension.
        ("Bulletin.PDF", "application/pdf"),
        ("/cache/downloads/Photo.JPG", "image/jpeg"),
        ("/cache/downloads/PHOTO.HEIC", "image/heic"),
        // What is not listed lets the system read the type from the name.
        ("README", ""),
        ("archive.tar.gz", ""),
        ("photo.unknown", ""),
    ] {
        assert_eq!(mime_type(Path::new(name)), kind, "{name}");
    }
}

#[test]
fn a_download_opens_through_the_platform_that_hands_files_over() {
    use super::{actions::open_resolved, actions::OpenFailure};
    let platform = PlatformServices::default();
    let report = Path::new("/cache/downloads/bulletin.pdf");
    let download = OpenFile::PrivatePath(report.to_owned());

    // Where the platform hands files to other applications, the download
    // goes to it, typed by its name.
    assert_eq!(open_resolved(&platform, &download, true), Ok(()));
    assert_eq!(
        platform.opened_files(),
        [(report.to_owned(), "application/pdf".to_owned())]
    );
    assert!(platform.urls().is_empty());
    // A type the name does not give is left to the system.
    let notes = OpenFile::PrivatePath(Path::new("/cache/downloads/README").to_owned());
    assert_eq!(open_resolved(&platform, &notes, true), Ok(()));
    assert_eq!(platform.opened_files()[1].1, "");

    // No application opens that kind of file: the message says so.
    platform.no_app.store(true, Ordering::SeqCst);
    assert_eq!(
        open_resolved(&platform, &download, true),
        Err(OpenFailure::NoApplication)
    );
    assert_eq!(OpenFailure::NoApplication.key(), "open-no-app");
    assert_eq!(OpenFailure::Refused.key(), "open-failed");

    // Elsewhere the platform opens a link to the download.
    assert_eq!(open_resolved(&platform, &download, false), Ok(()));
    assert_eq!(
        platform.urls(),
        [url::Url::from_file_path(report).unwrap().to_string()]
    );
    // The link opens without another hand-off: the platform still holds the
    // two downloads above and the one it refused.
    assert_eq!(platform.opened_files().len(), 3);
    // A link that is not a path of this file system is refused.
    let odd = OpenFile::PrivatePath(Path::new("relative.pdf").to_owned());
    assert_eq!(
        open_resolved(&platform, &odd, false),
        Err(OpenFailure::Refused)
    );

    // A link of the platform opens as it is; another address does not.
    let lent = OpenFile::ContentUri("content://dev.appolon.rustnote.files/downloads/b.pdf".into());
    assert_eq!(open_resolved(&platform, &lent, true), Ok(()));
    assert_eq!(
        platform.urls().last().unwrap(),
        "content://dev.appolon.rustnote.files/downloads/b.pdf"
    );
    let page = OpenFile::ContentUri("https://example.invalid/b.pdf".into());
    assert_eq!(
        open_resolved(&platform, &page, true),
        Err(OpenFailure::Refused)
    );
}

#[test]
fn an_opened_download_is_shared_from_the_disk_or_reported_gone() {
    use super::{actions::share_resolved, actions::ShareFailure};
    let platform = PlatformServices::default();
    // A download as the provider leaves it.
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let downloads =
        std::env::temp_dir().join(format!("rustnote-tests-{}-{unique}", std::process::id()));
    let photo = downloads.join("sortie.JPG");
    std::fs::create_dir_all(&downloads).unwrap();
    assert_eq!(
        share_resolved(&platform, &photo),
        Err(ShareFailure::Gone),
        "a download the system removed from the cache"
    );
    assert!(
        platform.shared_files().is_empty(),
        "nothing reaches the platform"
    );
    assert_eq!(ShareFailure::Gone.key(), "file-gone");

    std::fs::write(&photo, b"fixture").unwrap();
    assert_eq!(share_resolved(&platform, &photo), Ok(()));
    assert_eq!(
        platform.shared_files(),
        [(photo.clone(), "image/jpeg".to_owned())]
    );
    platform.share_refused.store(true, Ordering::SeqCst);
    assert_eq!(
        share_resolved(&platform, &photo),
        Err(ShareFailure::Refused)
    );
    assert_eq!(ShareFailure::Refused.key(), "share-failed");
    std::fs::remove_dir_all(&downloads).unwrap();
}

#[test]
fn snackbar_time_is_the_recommendation_of_the_system() {
    // The time the system asks for is the time the snackbar stays.
    assert_eq!(snackbar_duration(10_000), Duration::from_secs(10));
    assert_eq!(snackbar_duration(8_000), Duration::from_secs(8));
    // A shorter recommendation is not followed: eight seconds is the least
    // time to read the line and reach its action.
    assert_eq!(snackbar_duration(4_000), Duration::from_secs(8));
    assert_eq!(snackbar_duration(0), Duration::from_secs(8));
    assert_eq!(snackbar_duration(u64::MAX), Duration::from_millis(u64::MAX));
}

#[test]
fn safe_area_heights_follow_the_scale_factor() {
    assert_eq!(super::safe_lengths(120, 48, 3.0), (40.0, 16.0));
    assert_eq!(super::safe_lengths(80, 24, 1.5), (80.0 / 1.5, 16.0));
    assert_eq!(super::safe_lengths(120, 48, 0.0), (0.0, 0.0));
    assert_eq!(super::safe_lengths(120, 48, f32::NAN), (0.0, 0.0));
}

#[test]
fn generated_text_color_pairs_meet_normal_text_contrast() {
    use material_colors::{color::Rgb, dynamic_color::Variant, theme::ThemeBuilder};

    fn luminance(color: Rgb) -> f64 {
        let channel = |value| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.red) + 0.7152 * channel(color.green) + 0.0722 * channel(color.blue)
    }

    for seed in theme::SEEDS
        .into_iter()
        .chain([0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00])
    {
        let seed = Rgb::new((seed >> 16) as u8, (seed >> 8) as u8, seed as u8);
        let schemes = ThemeBuilder::with_source(seed)
            .variant(Variant::Vibrant)
            .build()
            .schemes;
        for roles in [schemes.light, schemes.dark] {
            for (background, foreground) in [
                (roles.surface, roles.on_surface),
                (roles.surface, roles.on_surface_variant),
                (roles.primary, roles.on_primary),
                (roles.primary_container, roles.on_primary_container),
                (roles.secondary_container, roles.on_secondary_container),
                (roles.tertiary_container, roles.on_tertiary_container),
                (roles.error_container, roles.on_error_container),
                (roles.inverse_surface, roles.inverse_on_surface),
            ] {
                let background = luminance(background);
                let foreground = luminance(foreground);
                let ratio =
                    (background.max(foreground) + 0.05) / (background.min(foreground) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "Text contrast is {ratio:.2} for seed {seed:?}"
                );
            }
        }
    }
}

#[test]
fn school_numbers_format_with_the_selected_locale() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for (locale, grouped, fractional) in [
        ("en", "1,234", "12,345.5"),
        ("es", "1234", "12.345,5"),
        ("fr", "1\u{202f}234", "12\u{202f}345,5"),
        ("it", "1.234", "12.345,5"),
    ] {
        assert!(pronote_i18n::set_locale(locale));
        assert_eq!(strings::number(1234.0, 0), grouped);
        assert_eq!(strings::decimal(12345.5), fractional);
    }
    assert!(pronote_i18n::set_locale("fr"));
}

#[test]
fn irregular_timetable_resolves_ends_and_separates_overlaps() {
    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let mut school = mock::snapshot(&scope).timetable;
    let start = timetable::monday(mock::today());
    let finish = start + Days::new(6);
    let grid = timetable::grid(&school, start, finish, mock::now()).unwrap();
    let first = grid
        .lessons
        .iter()
        .find(|row| row.lesson.id == "l0-0-0")
        .unwrap();
    let parallel = grid
        .lessons
        .iter()
        .find(|row| row.lesson.id == "parallel")
        .unwrap();
    assert_eq!(first.lanes, 2);
    assert_eq!(parallel.lanes, 2);
    assert_ne!(first.lane, parallel.lane);
    assert_eq!(
        timetable::lesson_end(first.lesson, &school)
            .unwrap()
            .format("%H:%M")
            .to_string(),
        "09:55"
    );
    let explicit = school
        .lessons
        .iter()
        .find(|row| row.id == "l0-3-1")
        .unwrap();
    assert_eq!(timetable::lesson_end(explicit, &school), explicit.ends);
    assert!(grid.ticks[2].1 - grid.ticks[1].1 > grid.ticks[1].1 - grid.ticks[0].1);
    assert_eq!(grid.now.unwrap().0, 3);
    school.slots.clear();
    assert!(timetable::grid(&school, start, finish, mock::now()).is_none());
    assert!(timetable::lesson_end(&school.lessons[0], &school).is_none());
}

#[test]
fn clock_advances_the_instances_local_date_through_midnight() {
    let local = mock::today().and_hms_opt(23, 59, 0).unwrap();
    let observed_at = Instant::now();
    let params = pronote_protocol::session::InstanceParams {
        demo_date: Some(local),
        server_date: Some(local - Days::new(1)),
        ..Default::default()
    };
    let clock = SchoolClock::from_instance(&params, observed_at).unwrap();
    assert_eq!(clock.at(observed_at), local);
    assert_eq!(
        clock.at(observed_at + Duration::from_secs(60)).date(),
        local.date().succ_opt().unwrap()
    );
}

#[test]
fn notification_links_round_trip_scoped_opaque_record_ids() {
    let target = NotificationTarget {
        scope: Scope {
            account: "family & school".into(),
            child: "Élève/19".into(),
        },
        route: SchoolRoute::Timetable {
            lesson: Some("lesson?&=".into()),
            date: Some(mock::today()),
        },
    };
    let route = platform::Route::Scoped(target);
    let link = route.link().unwrap();
    assert_eq!(platform::Route::from_link(&link), Some(route));
    assert!(NotificationTarget::from_link(&format!("{link}&target=other")).is_none());
    assert!(NotificationTarget::from_link("rustnote://grades").is_none());
}

#[test]
fn grade_details_keep_special_marks_and_omit_unpublished_statistics() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let mut school = mock::snapshot(&scope);
    let subject = &mut school.grades[1].subjects[0];
    subject.average = Average::default();
    let cases = [
        (GradeMark::Absent, "grade-absent"),
        (GradeMark::AbsentZero, "grade-absent-zero"),
        (GradeMark::Missing, "grade-missing"),
        (GradeMark::Excused, "grade-excused"),
        (GradeMark::Unfit, "grade-unfit"),
        (GradeMark::NotReturned, "grade-not-returned"),
        (GradeMark::NotReturnedZero, "grade-not-returned-zero"),
        (GradeMark::Congratulations, "grade-congratulations"),
        (GradeMark::Ungraded, "grade-ungraded"),
    ];
    let template = subject.grades[0].clone();
    subject.grades = cases
        .iter()
        .enumerate()
        .map(|(i, (mark, _))| Grade {
            id: format!("g-{i}"),
            mark: *mark,
            out_of: None,
            class_average: None,
            coefficient: if i == 0 { Some(1.25) } else { None },
            ..template.clone()
        })
        .collect();
    let detail = view::grade_detail(
        &school.grades[1].subjects[0],
        &school.grades[1],
        false,
        "",
        "20",
        "1",
    );
    assert!(detail.summary.is_empty());
    assert_eq!(detail.points.row_count(), 0);
    for (_, key) in cases {
        let label = t(key);
        assert!(!label.contains('|'));
        assert!(detail.rows.iter().any(|row| row.value == label));
    }
    assert!(detail
        .rows
        .iter()
        .any(|row| row.meta.contains(&strings::decimal(1.25).to_string())));

    // Averages format consistently with two decimals in the active locale.
    let original = pronote_i18n::locale().id;
    school.grades[1].subjects[0].average = Average {
        student: Some(16.0),
        class: Some(14.0),
        scale: Some(20.0),
        ..Average::default()
    };
    assert!(pronote_i18n::set_locale("fr"));
    assert_eq!(
        view::grade_detail(
            &school.grades[1].subjects[0],
            &school.grades[1],
            false,
            "",
            "20",
            "1"
        )
        .summary,
        "16,00 / 20 · Classe 14,00 / 20"
    );
    assert!(pronote_i18n::set_locale("en"));
    assert_eq!(
        view::grade_detail(
            &school.grades[1].subjects[0],
            &school.grades[1],
            false,
            "",
            "20",
            "1"
        )
        .summary,
        "16.00 / 20 · Class 14.00 / 20"
    );
    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn grade_simulator_computes_weighted_subject_and_overall_averages() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = pronote_i18n::locale().id;
    assert!(pronote_i18n::set_locale("en"));

    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let school = mock::snapshot(&scope);
    let period = &school.grades[1];
    let subject = &period.subjects[0];

    let (empty_subj, empty_overall) = view::simulate_grades(subject, period, "", "20", "1");
    assert!(empty_subj.is_empty());
    assert!(empty_overall.is_empty());

    // Accepts comma decimals (e.g. "19,5") and produces both subject and overall projections.
    let (sim_subj, sim_overall) = view::simulate_grades(subject, period, "19,5", "20", "2");
    assert!(sim_subj.contains("Subject average:"));
    assert!(sim_subj.contains("/ 20"));
    assert!(sim_overall.contains("Overall average:"));
    assert!(sim_overall.contains("/ 20"));

    // Rejects negative or absurd scores.
    let (bad_subj, _) = view::simulate_grades(subject, period, "-5", "20", "1");
    assert!(bad_subj.is_empty());
    let (huge_subj, _) = view::simulate_grades(subject, period, "100", "20", "1");
    assert!(huge_subj.is_empty());

    // Chart scale labels are populated when a subject has >= 2 dated numeric grades.
    let detail = view::grade_detail(subject, period, true, "18", "20", "1");
    assert!(detail.sim_enabled);
    assert!(!detail.chart_max.is_empty());
    assert!(!detail.chart_mid.is_empty());
    assert!(!detail.chart_min.is_empty());
    assert!(!detail.sim_subject.is_empty());

    let mut mixed = subject.clone();
    mixed.grades.truncate(4);
    mixed.grades[0].mark = GradeMark::Score(8.0);
    mixed.grades[0].out_of = Some(10.0);
    mixed.grades[0].coefficient = Some(1.0);
    mixed.grades[1].mark = GradeMark::AbsentZero;
    mixed.grades[1].coefficient = Some(1.0);
    mixed.grades[2].coefficient = Some(0.0);
    mixed.grades[3].optional = true;
    let (simulated, _) = view::simulate_grades(&mixed, period, "20", "20", "1");
    assert!(simulated.contains("12.00 / 20"), "{simulated}");
    assert!(view::simulate_grades(&mixed, period, "20", "0", "1")
        .0
        .is_empty());
    assert!(view::simulate_grades(&mixed, period, "20", "20", "-1")
        .0
        .is_empty());
    let detail = view::grade_detail(&mixed, period, false, "", "20", "1");
    assert!(detail.points.iter().any(|point| point.label == "16"));
    assert!(detail.rows.iter().any(|row| row.value == "8 / 10"));

    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn lesson_detail_links_homework_due_for_that_class() {
    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let school = mock::snapshot(&scope);
    let today = mock::today();
    let math_today = school
        .timetable
        .lessons
        .iter()
        .find(|lesson| lesson.starts.date() == today && lesson.subject.id == "s0")
        .expect("today's math lesson in mock fixtures");
    let detail = view::lesson_detail(math_today, &school.timetable, &school.homework);
    assert!(
        detail.rows.iter().any(|row| row.id == "homework/h1"),
        "expected today's math homework (h1) to be linked in the math lesson detail"
    );
    assert!(
        !detail.rows.iter().any(|row| row.id == "homework/h2"),
        "English homework (h2) must not appear under the Math lesson"
    );
}

#[test]
fn day_schedule_summary_excludes_cancelled_lessons_from_effective_span() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = pronote_i18n::locale().id;
    assert!(pronote_i18n::set_locale("en"));

    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let school = mock::snapshot(&scope);
    let today = mock::today();
    let mut lessons: Vec<_> = school
        .timetable
        .lessons
        .iter()
        .filter(|lesson| lesson.starts.date() == today)
        .collect();
    lessons.sort_by_key(|lesson| lesson.starts);

    // Thursday in mock fixtures has 5 lessons with 1 cancelled (slot 3).
    let summary = view::day_schedule_summary(&lessons, &school.timetable);
    assert!(summary.contains("08:15 – 16:25"), "summary was: {summary}");
    assert!(summary.contains("4 classes"), "summary was: {summary}");
    assert!(summary.contains("1 cancelled"), "summary was: {summary}");

    // If the first lesson is cancelled, the effective start shifts to the next active lesson.
    let mut modified_first = lessons[0].clone();
    modified_first.status = LessonStatus::Cancelled;
    let mut shifted = vec![&modified_first];
    shifted.extend_from_slice(&lessons[1..]);
    let shifted_summary = view::day_schedule_summary(&shifted, &school.timetable);
    assert!(
        shifted_summary.contains("10:15 – 16:25"),
        "shifted summary was: {shifted_summary}"
    );
    assert!(
        shifted_summary.contains("3 classes"),
        "shifted summary was: {shifted_summary}"
    );
    assert!(
        shifted_summary.contains("2 cancelled"),
        "shifted summary was: {shifted_summary}"
    );

    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn next_school_day_skips_today_and_cancelled_only_days() {
    let scope = Scope {
        account: "student".into(),
        child: "lea".into(),
    };
    let mut school = mock::snapshot(&scope);
    let today = mock::today();
    let tomorrow = today + Days::new(1);
    assert_eq!(
        view::next_school_day(&school.timetable, today),
        Some(tomorrow)
    );

    // If all of tomorrow's lessons are cancelled, it skips to the next active day (Monday).
    for lesson in &mut school.timetable.lessons {
        if lesson.starts.date() == tomorrow {
            lesson.status = LessonStatus::Cancelled;
        }
    }
    assert_eq!(
        view::next_school_day(&school.timetable, today),
        Some(today + Days::new(4))
    );
}

#[test]
fn credentials_do_not_format_secrets() {
    let value = Credentials {
        password: "my-secret".into(),
        username: "my-login".into(),
        ..Credentials::default()
    };
    let debug = format!("{value:?}");
    assert!(!debug.contains("my-secret") && !debug.contains("my-login"));
}

#[test]
fn fluent_counts_at_zero_one_and_two_in_every_locale() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let cases = [
        (
            "fr",
            [
                "Aucun message non lu",
                "1 message non lu",
                "2 messages non lus",
            ],
            ["0 absence", "1 absence", "2 absences"],
        ),
        (
            "en",
            [
                "No unread messages",
                "1 unread message",
                "2 unread messages",
            ],
            ["0 absences", "1 absence", "2 absences"],
        ),
        (
            "es",
            [
                "Ningún mensaje sin leer",
                "1 mensaje sin leer",
                "2 mensajes sin leer",
            ],
            ["0 ausencias", "1 ausencia", "2 ausencias"],
        ),
        (
            "it",
            [
                "Nessun messaggio non letto",
                "1 messaggio non letto",
                "2 messaggi non letti",
            ],
            ["0 assenze", "1 assenza", "2 assenze"],
        ),
    ];
    let original = pronote_i18n::locale().id;
    for (language, messages, absences) in cases {
        assert!(pronote_i18n::set_locale(language));
        for (i, (message, absence)) in messages.into_iter().zip(absences).enumerate() {
            assert_eq!(count("unread-messages", i), message);
            assert_eq!(count("absence-count", i), absence);
        }
    }
    assert_eq!(count("absent-hours", 1), "1 ora di assenza");
    assert_eq!(count("absent-hours", 2), "2 ore di assenza");
    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn homework_page_sorts_by_due_date_and_merges_date_groups() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = pronote_i18n::locale().id;
    assert!(pronote_i18n::set_locale("fr"));

    let today = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let item = |id: &str, due: (i32, u32, u32), title: &str| Homework {
        id: id.into(),
        subject: Subject {
            id: id.into(),
            name: title.into(),
            short_name: title.into(),
            color: 0xff1b6ef3,
        },
        due: NaiveDate::from_ymd_opt(due.0, due.1, due.2).unwrap(),
        title: title.into(),
        description: String::new(),
        done: false,
        manual_switch: true,
        attachments: Vec::new(),
    };
    let homework = vec![
        item("t1", (2026, 9, 22), "Mathématiques"),
        item("f1", (2026, 9, 25), "Histoire"),
        item("o1", (2026, 9, 18), "Anglais"),
        item("w1", (2026, 9, 23), "Français"),
        item("t2", (2026, 9, 22), "Physique"),
        item("o2", (2026, 9, 19), "SVT"),
        item("d0", (2026, 9, 21), "Espagnol"),
    ];

    let rows = view::homework_rows(&homework, 0, today, &HashMap::new());
    let ids: Vec<_> = rows.iter().map(|row| row.id.as_str()).collect();
    let groups: Vec<_> = rows.iter().map(|row| row.group.as_str()).collect();

    assert_eq!(ids, vec!["o1", "o2", "d0", "t1", "t2", "w1", "f1"]);
    assert_eq!(
        groups,
        vec![
            "En retard",
            "",
            "Aujourd'hui",
            "Demain",
            "",
            "Mercredi 23 septembre",
            "Vendredi 25 septembre",
        ]
    );

    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn homework_rows_name_the_assignment_under_its_subject() {
    let _locale = LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = pronote_i18n::locale().id;
    assert!(pronote_i18n::set_locale("en"));
    let today = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let item = |title: &str, description: &str| Homework {
        id: "h".into(),
        subject: Subject {
            id: "m".into(),
            name: "MATHÉMATIQUES".into(),
            short_name: "MATHS".into(),
            color: 0xff1b6ef3,
        },
        due: today,
        title: title.into(),
        description: description.into(),
        done: false,
        manual_switch: true,
        attachments: Vec::new(),
    };

    // An instance gives most assignments no theme: the row names the
    // assignment under its subject, as two of one subject differ only there.
    let rows = view::homework_rows(
        &[item("", "Exercices n°5, 6 et 7 p.43")],
        0,
        today,
        &HashMap::new(),
    );
    assert_eq!(rows[0].title, "MATHÉMATIQUES");
    assert_eq!(rows[0].subtitle, "Exercices n°5, 6 et 7 p.43");

    // A theme stays the first line, with the subject under it.
    let rows = view::homework_rows(
        &[item("Fractions", "Exercices n°5")],
        0,
        today,
        &HashMap::new(),
    );
    assert_eq!(rows[0].title, "Fractions");
    assert_eq!(rows[0].subtitle, "MATHÉMATIQUES");

    // The first line of a text of several lines is the one shown.
    let rows = view::homework_rows(
        &[item("", "\n  Lire le document 2\nRépondre aux questions")],
        0,
        today,
        &HashMap::new(),
    );
    assert_eq!(rows[0].subtitle, "Lire le document 2");

    assert!(pronote_i18n::set_locale(original));
}

#[test]
fn free_period_ends_at_the_next_active_lesson() {
    let school = mock::snapshot(&Scope {
        account: "student".into(),
        child: "lea".into(),
    });
    let grid = &school.timetable;
    let lesson = |hour, status| {
        let mut item = grid.lessons[0].clone();
        item.starts = mock::today().and_hms_opt(hour, 0, 0).unwrap();
        item.ends = Some(item.starts + chrono::Duration::hours(1));
        item.status = status;
        item
    };
    let first = lesson(8, LessonStatus::Scheduled);
    let cancelled = lesson(10, LessonStatus::Cancelled);
    let last = lesson(11, LessonStatus::Scheduled);
    let rows = view::lesson_rows(&[&first, &cancelled, &last], grid, first.starts);
    assert!(rows[1].critical && rows[1].gap_label.is_empty());
    assert!(!rows[2].gap_label.is_empty());

    let mut unknown = cancelled;
    unknown.status = LessonStatus::Scheduled;
    unknown.ends = None;
    unknown.place = None;
    let rows = view::lesson_rows(&[&first, &unknown, &last], grid, first.starts);
    assert!(rows[2].gap_label.is_empty());
}

#[test]
fn searching_grouped_rows_keeps_the_heading_of_each_match() {
    let row = |title: &str, group: &str| crate::ui::Entry {
        title: title.into(),
        group: group.into(),
        ..Default::default()
    };
    let rows = vec![
        row("Late", "Monday"),
        row("Absent", ""),
        row("Absent again", ""),
        row("Late", "Tuesday"),
    ];
    let found: Vec<_> = view::filter_entries(rows, "absent")
        .into_iter()
        .map(|row| (row.title.to_string(), row.group.to_string()))
        .collect();
    assert_eq!(
        found,
        [
            ("Absent".to_string(), "Monday".to_string()),
            ("Absent again".to_string(), String::new()),
        ]
    );
}
