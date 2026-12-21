use std::path::PathBuf;

use chrono::{Days, NaiveDate};
use pronote_core::repository::{
    Fetched, Freshness as CacheFreshness, PeriodSelection, WriteOutcome as CoreWrite,
};

use super::*;

const HOMEWORK_LOOKBACK: Days = Days::new(14);
const HOMEWORK_LOOKAHEAD: Days = Days::new(14);

fn homework_range(today: NaiveDate) -> (NaiveDate, NaiveDate) {
    (
        today.checked_sub_days(HOMEWORK_LOOKBACK).unwrap_or(today),
        today.checked_add_days(HOMEWORK_LOOKAHEAD).unwrap_or(today),
    )
}

fn period_tab(tab: PeriodTab) -> u32 {
    match tab {
        PeriodTab::Grades => 198,
        PeriodTab::Skills => 201,
        PeriodTab::Reports => 13,
    }
}

fn period_selection(id: Option<&str>) -> Result<PeriodSelection, ProviderError> {
    id.map(|id| {
        let identity = pronote_protocol::crypto::from_hex(id).ok_or(ProviderError::Unavailable)?;
        serde_json::from_slice(&identity)
            .map(PeriodSelection::Identity)
            .map_err(|_| ProviderError::Unavailable)
    })
    .unwrap_or(Ok(PeriodSelection::Default))
}

fn periods_key(scope: &Scope, tab: PeriodTab) -> String {
    format!(
        "account/{}/ui/periods-v1/{}/{tab:?}",
        scope.account, scope.child
    )
}

impl LiveProvider {
    pub(super) async fn cached(
        &self,
        scope: &Scope,
        key: &ReadKey,
    ) -> Result<Resource<SchoolResource>, ProviderError> {
        let stores = self.stores().await?;
        // A session the user chose not to keep has no entry in the account
        // index. Its copy is in the cache of its connection, in memory.
        let temporary = {
            let connection = self.connection(&scope.account);
            let connection = connection.lock().await;
            connection
                .signed
                .as_ref()
                .filter(|signed| signed.temporary)
                .and_then(|signed| {
                    signed
                        .roster
                        .account(scope)
                        .cloned()
                        .map(|account| (account, signed.cache.clone()))
                })
        };
        let this = self.clone();
        let scope = scope.clone();
        let key = key.clone();
        let runtime = tokio::runtime::Handle::current();
        blocking(move || {
            let (account, cache): (Account, Arc<dyn Cache>) = match temporary {
                Some(temporary) => temporary,
                None => {
                    let account = stores.accounts.get(&scope.account).map_err(account_error)?;
                    let roster = this.0.roster.read().expect("account roster");
                    let account = roster
                        .get(&scope.account)
                        .and_then(|row| row.account(&scope))
                        .cloned()
                        .or_else(|| {
                            (account.space == Space::Student && scope.child == "student")
                                .then_some(account)
                        })
                        .ok_or(ProviderError::Forbidden)?;
                    (account, stores.cache.clone())
                }
            };
            let repository = Repository::cached_only(account, cache.clone());
            runtime.block_on(this.project(
                &scope,
                &key,
                ReadMode::CacheOnly,
                &repository,
                &cache,
                None,
            ))
        })
        .await
    }

    pub(super) async fn read_live(
        &self,
        scope: Scope,
        key: ReadKey,
        mode: ReadMode,
    ) -> Result<Resource<SchoolResource>, ProviderError> {
        let connection = self.connection(&scope.account);
        let mut connection = connection.lock().await;
        let mut retry = true;
        let result = loop {
            let result = async {
                let signed = self.signed(&scope.account, &mut connection).await?;
                let repository = signed.repository(&scope)?;
                let files = signed
                    .roster
                    .client
                    .children
                    .iter()
                    .any(|child| child.id == scope.child && child.access.files);
                self.project(&scope, &key, mode, &repository, &signed.cache, Some(files))
                    .await
            }
            .await;
            // Rebuild a read once with a fresh session and fresh references.
            let failure = match &result {
                Err(error) => Some(*error),
                Ok(Resource {
                    freshness: Freshness::Stale { cause, .. },
                    ..
                }) => *cause,
                _ => None,
            };
            if !retry
                || matches!(
                    failure,
                    Some(
                        ProviderError::Offline
                            | ProviderError::Timeout
                            | ProviderError::Suspended
                            | ProviderError::RateLimited
                    )
                )
                || !connection
                    .signed
                    .as_ref()
                    .is_some_and(|signed| !signed.temporary && signed.api.generation() != 0)
            {
                break result;
            }
            retry = false;
        };
        let error = match &result {
            Ok(Resource {
                freshness:
                    Freshness::Stale {
                        cause: Some(ProviderError::Offline),
                        ..
                    },
                ..
            })
            | Err(ProviderError::Offline) => Some(ProviderError::Offline),
            Err(error @ ProviderError::Timeout) => Some(*error),
            _ => None,
        };
        if let Some(error) = error.filter(|_| connection.signed.is_some()) {
            // A transport failure can leave the request number ambiguous.
            // Retire the session before sending another RPC on it.
            connection.signed = None;
            connection.failure = Some((Instant::now(), error));
        }
        drop(connection);
        if let Err(
            error @ (ProviderError::Offline
            | ProviderError::Timeout
            | ProviderError::InstanceUnavailable
            | ProviderError::SignInRequired
            | ProviderError::RateLimited
            | ProviderError::Suspended),
        ) = result
        {
            if let Ok(mut previous) = self.cached(&scope, &key).await {
                if let Some(fetched_at) = previous.freshness.fetched_at() {
                    previous.freshness = Freshness::Stale {
                        fetched_at,
                        cause: Some(error),
                    };
                }
                return Ok(previous);
            }
        }
        result
    }

    async fn project(
        &self,
        scope: &Scope,
        key: &ReadKey,
        mode: ReadMode,
        repo: &Repository,
        cache: &Arc<dyn Cache>,
        live_files: Option<bool>,
    ) -> Result<Resource<SchoolResource>, ProviderError> {
        let map_error = |error| {
            if mode == ReadMode::CacheOnly {
                match &error {
                    RepositoryError::Offline | RepositoryError::Missing(_) => {
                        ProviderError::CacheMiss
                    }
                    _ => repo_error(error),
                }
            } else {
                repo_error(error)
            }
        };
        macro_rules! read {
            ($normal:ident, $refresh:ident, ($($arg:expr),*), $projection:expr) => {{
                let fetched = match mode {
                    ReadMode::Force => repo.$refresh($($arg),*).await,
                    _ => repo.$normal($($arg),*).await,
                }.map_err(map_error)?;
                projected(fetched, mode, $projection)
            }};
        }
        let resource = match key {
            ReadKey::Home => read!(home, refresh_home, (), |home: core::Home| {
                SchoolResource::Home(Box::new(SchoolData {
                    home_date: home.date,
                    timetable: mapping::timetable("home", home.timetable),
                    homework: mapping::homework(home.homework),
                    home_grades: Some(mapping::grades(home.grades, String::new())),
                    outside_connection_hours: home.outside_connection_hours,
                    documents_to_sign: home
                        .documents_to_sign
                        .and_then(|n| n.try_into().ok())
                        .unwrap_or_default(),
                    school_links: mapping::school_links(home.useful_links),
                    home_menus: mapping::menus(home.menus),
                    discussions: home
                        .discussions
                        .into_iter()
                        .map(mapping::discussion)
                        .collect(),
                    information: mapping::news(home.news),
                    attendance: mapping::attendance(home.attendance),
                    ..SchoolData::default()
                }))
            }),
            ReadKey::Timetable { first, last } => read!(
                timetable_range,
                refresh_timetable_range,
                (*first, *last),
                |rows| SchoolResource::Timetable(mapping::timetable("timetable", rows))
            ),
            ReadKey::Homework { today } => {
                let (from, to) = homework_range(*today);
                let mut fetched = match mode {
                    ReadMode::Force => repo.refresh_homework(from, to).await,
                    _ => repo.homework(from, to).await,
                }
                .map_err(map_error)?;
                if fetched.data.is_empty() {
                    fetched = home_assignments(repo, mode, from, to, fetched).await;
                }
                projected(fetched, mode, |rows| {
                    SchoolResource::Homework(mapping::homework(rows))
                })
            }
            ReadKey::Periods(tab) => {
                let key = periods_key(scope, *tab);
                if mode == ReadMode::CacheOnly {
                    let (raw, stamp) = cache
                        .try_get(&key)
                        .map_err(store_error)?
                        .ok_or(ProviderError::CacheMiss)?;
                    Resource {
                        data: SchoolResource::Periods(
                            serde_json::from_str(&raw).map_err(|_| ProviderError::CacheMiss)?,
                        ),
                        freshness: Freshness::Cached {
                            fetched_at: DateTime::from_timestamp(stamp, 0)
                                .ok_or(ProviderError::CacheMiss)?,
                        },
                    }
                } else {
                    let periods =
                        mapping::periods(repo.periods(period_tab(*tab)).await.map_err(map_error)?);
                    let cache = cache.clone();
                    let stored = periods.clone();
                    if let Err(error) =
                        blocking(move || save_json(cache.as_ref(), &key, &stored)).await
                    {
                        log::warn!("Could not cache school periods: {error}");
                    }
                    Resource::fresh(SchoolResource::Periods(periods))
                }
            }
            ReadKey::Grades(id) => {
                let selection = period_selection(id.as_deref())?;
                read!(grades, refresh_grades, (selection), |rows| {
                    SchoolResource::Grades(vec![mapping::grades(
                        rows,
                        id.clone().unwrap_or_default(),
                    )])
                })
            }
            ReadKey::Skills(id) => {
                let selection = period_selection(id.as_deref())?;
                read!(evaluations, refresh_evaluations, (selection), |rows| {
                    SchoolResource::Skills(mapping::skills(rows, id.clone().unwrap_or_default()))
                })
            }
            ReadKey::Reports(_) | ReadKey::Detail(DetailKey::Report(_)) => {
                let (id, detail) = match key {
                    ReadKey::Reports(id) => (id.clone().unwrap_or_default(), false),
                    ReadKey::Detail(DetailKey::Report(id)) => (id.clone(), true),
                    _ => unreachable!(),
                };
                let selection = period_selection((!id.is_empty()).then_some(id.as_str()))?;
                let period = if mode == ReadMode::CacheOnly {
                    None
                } else {
                    repo.periods(13)
                        .await
                        .map_err(map_error)?
                        .periods
                        .into_iter()
                        .find(|row| mapping::period_id(row) == id)
                };
                let files = live_files.unwrap_or(true);
                read!(report_card, refresh_report_card, (selection), |row| {
                    let report = mapping::report(
                        row,
                        id,
                        period.and_then(|period| period.publication_date),
                        files,
                    );
                    if detail {
                        SchoolResource::Report(report)
                    } else {
                        SchoolResource::Reports(vec![report])
                    }
                })
            }
            ReadKey::Attendance => read!(
                absences_for_year,
                refresh_absences_for_year,
                (),
                |rows: core::Attendance| SchoolResource::Attendance(mapping::attendance(
                    rows.events
                ))
            ),
            ReadKey::Messages => read!(
                discussions,
                refresh_discussions,
                (false),
                |rows: core::Discussions| SchoolResource::Messages(
                    rows.rows.into_iter().map(mapping::discussion).collect()
                )
            ),
            ReadKey::News => {
                let fetched = match mode {
                    ReadMode::Force => repo.refresh_news().await,
                    _ => repo.news().await,
                }
                .map_err(map_error)?;
                let fetched = survey_details(repo, mode, fetched).await?;
                projected(fetched, mode, |rows| {
                    SchoolResource::News(mapping::news(received(rows)))
                })
            }
            ReadKey::Menus(date) => {
                // The server interprets the selected day in the school week.
                let date = self
                    .school_now(Some(scope))
                    .date()
                    .clamp(*date, date.checked_add_days(Days::new(6)).unwrap_or(*date));
                read!(menus, refresh_menus, (date), |rows: core::Menus| {
                    SchoolResource::Menus(mapping::menus(rows.days))
                })
            }
            ReadKey::Teachers => {
                let fetched = match mode {
                    ReadMode::Force => repo.refresh_teaching_staff().await,
                    _ => repo.teaching_staff().await,
                }
                .map_err(map_error)?;
                // The right to write to a person is published for the current
                // session only; a stored list keeps the page without the action.
                let mut recipients = Vec::new();
                if mode != ReadMode::CacheOnly {
                    match repo.message_recipients().await {
                        Ok(rows) => recipients = rows,
                        Err(error) => log::debug!("Could not list message recipients: {error}"),
                    }
                }
                projected(fetched, mode, |rows| {
                    SchoolResource::Teachers(mapping::staff(rows, &recipients))
                })
            }
            ReadKey::Identity if repo.account().space == Space::Student => read!(
                user_information,
                refresh_user_information,
                (),
                |row: core::UserInformation| {
                    let address = row
                        .address
                        .lines
                        .into_iter()
                        .chain(row.address.postal_code)
                        .chain(row.address.city)
                        .collect::<Vec<_>>()
                        .join("\n");
                    SchoolResource::Identity(Identity {
                        address,
                        email: row.email.unwrap_or_default(),
                    })
                }
            ),
            ReadKey::Identity => {
                return Ok(Resource::fresh(SchoolResource::Identity(
                    Identity::default(),
                )));
            }
            ReadKey::Agenda { first, .. } => {
                let week = repo.week_of(*first).await.map_err(map_error)?;
                read!(agenda, refresh_agenda, (week), |rows: core::Agenda| {
                    SchoolResource::Agenda(mapping::agenda(rows.items))
                })
            }
            ReadKey::LessonLog { first, last } => read!(
                lesson_log,
                refresh_lesson_log,
                (*first, *last),
                |log: core::LessonLog| SchoolResource::LessonLog(mapping::lesson_log(log))
            ),
            ReadKey::ContentsResources { first, last } => read!(
                lesson_log,
                refresh_lesson_log,
                (*first, *last),
                |log: core::LessonLog| {
                    SchoolResource::ContentsResources(mapping::contents_resources(log))
                }
            ),
            ReadKey::Detail(DetailKey::Discussion(id)) if mode != ReadMode::CacheOnly => {
                let rows = repo
                    .refresh_discussions(false)
                    .await
                    .map_err(map_error)?
                    .data
                    .rows;
                let row = unique(&rows, |row| mapping::discussion_id(row) == *id)?;
                let fetched = repo.messages(row).await.map_err(map_error)?;
                projected(fetched, mode, |messages| {
                    let mut discussion = mapping::discussion(row.clone());
                    discussion.messages = mapping::messages(id, messages.items);
                    SchoolResource::Discussion(discussion)
                })
            }
            ReadKey::Detail(DetailKey::Forum(id)) if mode != ReadMode::CacheOnly => {
                let topics = repo.refresh_forum_topics().await.map_err(map_error)?.data;
                let topic = unique(&topics, |row| mapping::forum_topic_id(row) == *id)?;
                let fetched = repo.forum_conversation(topic).await.map_err(map_error)?;
                projected(fetched, mode, |conversation| {
                    SchoolResource::Discussion(mapping::forum_conversation(conversation))
                })
            }
            ReadKey::Detail(DetailKey::Lesson(id)) => {
                let (source, date, record) = id
                    .split_once('/')
                    .and_then(|(source, rest)| {
                        let (date, id) = rest.split_once('/')?;
                        Some((source, date.parse::<NaiveDate>().ok()?, id))
                    })
                    .ok_or(ProviderError::Unavailable)?;
                let timetable = lesson_source(repo, mode, source, date)
                    .await
                    .map_err(map_error)?;
                let row = unique(&timetable.lessons, |row| mapping::lesson_id(row) == record)?;
                let detail = repo.lesson_content(row).await.map_err(map_error)?;
                projected(detail, mode, |log| {
                    SchoolResource::LessonContent(LessonContent {
                        lesson_id: id.clone(),
                        content: log
                            .entries
                            .iter()
                            .flat_map(|entry| &entry.entries)
                            .map(|row| row.description.plain_text())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        attachments: log
                            .entries
                            .iter()
                            .flat_map(|entry| &entry.entries)
                            .flat_map(|row| {
                                mapping::attachments(&format!("lesson/{id}"), &row.attachments)
                            })
                            .collect(),
                    })
                })
            }
            ReadKey::Detail(_) if mode == ReadMode::CacheOnly => {
                return Err(ProviderError::CacheMiss)
            }
            ReadKey::Documents => read!(
                document_inbox,
                refresh_document_inbox,
                (),
                |inbox: core::DocumentInbox| {
                    SchoolResource::Documents(mapping::document_inbox(inbox))
                }
            ),
            ReadKey::DigitalTextbooks => read!(
                digital_textbooks,
                refresh_digital_textbooks,
                (),
                |rows: Vec<core::KioskResource>| {
                    SchoolResource::DigitalTextbooks(mapping::digital_textbooks(rows))
                }
            ),
            ReadKey::PedagogicalForums => {
                read!(forum_topics, refresh_forum_topics, (), |rows: Vec<
                    core::ForumTopic,
                >| {
                    SchoolResource::PedagogicalForums(mapping::forum_topics(rows))
                })
            }
            ReadKey::Detail(_) => return Err(ProviderError::Unsupported),
        };
        Ok(resource)
    }

    /// Sends one write. An error means that nothing went out: it rose in the
    /// sign-in or in a lookup before the write. The result of the write
    /// itself is always an outcome.
    pub(super) async fn submit(
        &self,
        scope: Scope,
        mutation: Mutation,
    ) -> Result<WriteOutcome, ProviderError> {
        // An error that comes back here rose before the write went out, so
        // its outcome is known: the controller must not treat it as a write
        // that may have gone through.
        Ok(match self.send_write(scope, mutation).await {
            Ok(outcome) => outcome,
            Err(error) => WriteOutcome::Failed(error),
        })
    }

    async fn send_write(
        &self,
        scope: Scope,
        mutation: Mutation,
    ) -> Result<WriteOutcome, ProviderError> {
        if self.0.demo || !ONE_SHOT_AVAILABLE {
            return Ok(WriteOutcome::Failed(ProviderError::Unsupported));
        }
        let connection = self.connection(&scope.account);
        let mut connection = connection.lock().await;
        let repository = self
            .signed(&scope.account, &mut connection)
            .await?
            .repository(&scope)?;
        let result = match mutation {
            Mutation::Homework { id, done } => {
                let today = self.school_now(Some(&scope)).date();
                let rows = current_homework(&repository, today, &id).await?;
                let row = unique(&rows, |row| mapping::homework_id(row) == id)?;
                repository.set_homework_done(row, done).await
            }
            Mutation::ReadNews { id } => {
                let rows = repository
                    .refresh_news()
                    .await
                    .map_err(repo_error)?
                    .data
                    .modes
                    .into_iter()
                    .filter(|row| row.kind == Some(0))
                    .flat_map(|row| row.items)
                    .collect::<Vec<_>>();
                let row = unique(&rows, |row| mapping::news_id(row) == id)?;
                repository.mark_news_read(row).await
            }
            Mutation::Vote { id, option } => {
                let rows = received(repository.refresh_news().await.map_err(repo_error)?.data);
                let row = unique(&rows, |row| mapping::news_id(row) == id)?;
                // The questions of a survey come with its detail, as they do for the page.
                let detail = match row.details {
                    Some(_) => None,
                    None => Some(repository.news_detail(row).await.map_err(repo_error)?),
                };
                let item = detail.as_ref().unwrap_or(row);
                let answer = mapping::answer(item, option).ok_or(ProviderError::Unsupported)?;
                repository.answer_survey(item, &[answer]).await
            }
            Mutation::ReadThread { id } => {
                let thread = current_discussion(&repository, &id).await?;
                repository.set_discussion_read(&thread, true).await
            }
            Mutation::Send {
                target: MessageTarget::Reply(id),
                body,
                ..
            } => {
                // The server names the message a reply answers in the messages
                // of the discussion, for this session only.
                let thread = current_discussion(&repository, &id).await?;
                let messages = repository.messages(&thread).await.map_err(repo_error)?;
                let reply = messages
                    .data
                    .reply_context
                    .ok_or(ProviderError::Unsupported)?;
                repository.reply_to_discussion(&reply, None, &body).await
            }
            Mutation::Send {
                target: MessageTarget::Recipient(id),
                subject,
                body,
            } => {
                let rows = repository.message_recipients().await.map_err(repo_error)?;
                let recipient = unique(&rows, |row| {
                    mapping::record_id(row.reference.label.trim()) == id
                })?;
                repository
                    .send_message(&subject, &body, std::slice::from_ref(recipient))
                    .await
            }
        };
        Ok(match result {
            Ok(CoreWrite::Accepted { .. }) => WriteOutcome::Committed { thread: None },
            Ok(CoreWrite::DeliveryBlocked(_) | CoreWrite::RecipientRefused(_)) => {
                WriteOutcome::Failed(ProviderError::Forbidden)
            }
            Err(RepositoryError::WriteCommitted(_)) => {
                WriteOutcome::CommittedCacheFailed { thread: None }
            }
            Err(RepositoryError::WriteUncertain(_)) => WriteOutcome::Uncertain,
            Err(error) => WriteOutcome::Failed(repo_error(error)),
        })
    }

    pub(super) async fn download(
        &self,
        scope: Scope,
        file: FileRequest,
    ) -> Result<OpenFile, ProviderError> {
        let connection = self.connection(&scope.account);
        let mut connection = connection.lock().await;
        let repo = self
            .signed(&scope.account, &mut connection)
            .await?
            .repository(&scope)?;
        let (name, bytes) = match file {
            FileRequest::Report(id) => {
                let period = period_selection(Some(&id))?;
                let report = repo.report_card(period.clone()).await.map_err(repo_error)?;
                if report.data.availability.published() != Some(true) {
                    return Err(ProviderError::Forbidden);
                }
                (
                    "report.pdf".to_owned(),
                    repo.report_pdf(period).await.map_err(repo_error)?,
                )
            }
            FileRequest::Attachment(reference) if ATTACHMENT_AVAILABLE => {
                let rows = self.resolve_files(&repo, &scope, &reference).await?;
                let (_, id) = reference
                    .rsplit_once('/')
                    .ok_or(ProviderError::Unavailable)?;
                let file = unique(&rows, |row| mapping::attachment_id(row) == id)?;
                let name = file
                    .filename
                    .as_deref()
                    .unwrap_or(&file.reference.label)
                    .to_owned();
                (
                    name,
                    repo.download_attachment(file).await.map_err(repo_error)?,
                )
            }
            FileRequest::Attachment(_) => return Err(ProviderError::Unsupported),
        };
        // The download goes where the platform serves files to other
        // applications, the one place another one can read them from. The
        // connection is released first: reads and writes of the account
        // wait on it, and they do not depend on the file being saved.
        drop(connection);
        let services = self.0.services.clone();
        let path = blocking(move || save_download(services.as_ref(), &name, &bytes)).await?;
        Ok(OpenFile::PrivatePath(path))
    }

    async fn resolve_files(
        &self,
        repo: &Repository,
        scope: &Scope,
        reference: &str,
    ) -> Result<Vec<core::Attachment>, ProviderError> {
        let parts: Vec<_> = reference.split('/').collect();
        match parts.as_slice() {
            ["homework", id, _] => {
                let today = self.school_now(Some(scope)).date();
                let rows = current_homework(repo, today, id).await?;
                Ok(unique(&rows, |row| mapping::homework_id(row) == *id)?
                    .attachments
                    .clone())
            }
            ["news", id, _] => {
                let page = repo.refresh_news().await.map_err(repo_error)?;
                let rows = page
                    .data
                    .modes
                    .into_iter()
                    .filter(|mode| mode.kind == Some(0))
                    .flat_map(|mode| mode.items)
                    .collect::<Vec<_>>();
                let item = unique(&rows, |row| mapping::news_id(row) == *id)?;
                let item = repo.news_detail(item).await.map_err(repo_error)?;
                Ok(item
                    .details
                    .into_iter()
                    .flat_map(|detail| detail.components)
                    .flat_map(|component| component.attachments)
                    .collect())
            }
            ["message", thread, id, _] => {
                let page = repo.refresh_discussions(false).await.map_err(repo_error)?;
                let discussion = unique(&page.data.rows, |row| {
                    mapping::discussion_id(row) == *thread
                })?;
                let messages = repo.messages(discussion).await.map_err(repo_error)?;
                Ok(unique(&messages.data.items, |row| {
                    mapping::message_id(thread, row) == *id
                })?
                .attachments
                .clone())
            }
            ["log", date, row, _] => {
                let date = date.parse().map_err(|_| ProviderError::Unavailable)?;
                let first = super::super::timetable::monday(date);
                let last = first.checked_add_days(Days::new(6)).unwrap_or(date);
                let log = repo
                    .refresh_lesson_log(first, last)
                    .await
                    .map_err(repo_error)?;
                let entry = unique(&log.data.entries, |entry| mapping::log_id(entry) == *row)?;
                Ok(entry
                    .entries
                    .iter()
                    .flat_map(|part| part.attachments.clone())
                    .collect())
            }
            ["lesson", source, date, id, _] => {
                let date = date.parse().map_err(|_| ProviderError::Unavailable)?;
                let table = lesson_source(repo, ReadMode::Force, source, date)
                    .await
                    .map_err(repo_error)?;
                let lesson = unique(&table.lessons, |row| mapping::lesson_id(row) == *id)?;
                let log = repo.lesson_content(lesson).await.map_err(repo_error)?;
                Ok(log
                    .data
                    .entries
                    .into_iter()
                    .flat_map(|row| row.entries)
                    .flat_map(|row| row.attachments)
                    .collect())
            }
            ["document", source, id, _] => {
                let inbox = repo.refresh_document_inbox().await.map_err(repo_error)?;
                if *source == "requested" {
                    return Ok(unique(&inbox.data.requested, |row| {
                        mapping::document_request_id(source, row) == *id
                    })?
                    .attachments
                    .clone());
                }
                let rows: Vec<_> = match *source {
                    "reports" => inbox.data.reports,
                    "competencies" => inbox.data.competencies,
                    "diploma" => inbox.data.diploma.into_iter().collect(),
                    "school" => inbox.data.school,
                    "member" => inbox.data.member,
                    "inbox" => inbox.data.inbox,
                    "deposited" => inbox.data.deposited,
                    "pending-signatures" => inbox.data.pending_signatures,
                    _ => Vec::new(),
                };
                if rows.is_empty() && *source != "diploma" {
                    return Err(ProviderError::Unavailable);
                }
                Ok(
                    unique(&rows, |row| mapping::document_id(source, row) == *id)?
                        .attachments
                        .clone(),
                )
            }
            ["pedagogical-forum", topic, post, _] => {
                let topics = repo.refresh_forum_topics().await.map_err(repo_error)?.data;
                let topic_row = unique(&topics, |row| mapping::forum_topic_id(row) == *topic)?;
                let conversation = repo
                    .forum_conversation(topic_row)
                    .await
                    .map_err(repo_error)?;
                let post = unique(&conversation.data.posts, |row| {
                    mapping::forum_post_id(topic, row) == *post
                })?;
                Ok(post.attachments.clone())
            }
            _ => Err(ProviderError::Unavailable),
        }
    }
}

/// Assignments of the home page that fall in a window, when the dated request
/// of that window brought none. The demonstration instance answers a dated
/// request with the assignments still to come on its own clock, whichever
/// weeks were asked for, while its home page follows the date it publishes.
/// A home page that cannot be read, or that holds nothing for the window,
/// leaves the result of the window as it came.
async fn home_assignments(
    repo: &Repository,
    mode: ReadMode,
    from: NaiveDate,
    to: NaiveDate,
    window: Fetched<Vec<core::Homework>>,
) -> Fetched<Vec<core::Homework>> {
    let home = match mode {
        ReadMode::Force => repo.refresh_home().await,
        _ => repo.home().await,
    };
    let Ok(home) = home else {
        return window;
    };
    let tasks: Vec<_> = home
        .data
        .homework
        .into_iter()
        .filter(|task| task.due.is_none_or(|due| (from..=to).contains(&due)))
        .collect();
    if tasks.is_empty() {
        return window;
    }
    Fetched {
        data: tasks,
        freshness: home.freshness,
        fetched_at: home.fetched_at,
        refresh_error: home.refresh_error,
        cache_error: home.cache_error,
    }
}

/// The items the account received, out of the views of a news page.
fn received(rows: core::News) -> Vec<core::NewsItem> {
    rows.modes
        .into_iter()
        .filter(|mode| mode.kind == Some(0))
        .flat_map(|mode| mode.items)
        .collect()
}

/// Completes the surveys of a news page with their questions. The page names
/// a survey without its questions: they come with the item's detail, one
/// request per survey. A page read from the cache carries no reference a
/// detail request may name, so it is asked from the server again first; when
/// that fails, the page is shown as stored, with the failure reported with it.
async fn survey_details(
    repo: &Repository,
    mode: ReadMode,
    mut fetched: Fetched<core::News>,
) -> Result<Fetched<core::News>, ProviderError> {
    // Asks for the questions of every survey of a page. Tells whether the
    // page came from the cache, which the first survey that needs them shows.
    async fn complete(repo: &Repository, news: &mut core::News) -> Result<bool, RepositoryError> {
        for item in news
            .modes
            .iter_mut()
            .filter(|mode| mode.kind == Some(0))
            .flat_map(|mode| &mut mode.items)
        {
            if !item.is_survey || item.details.is_some() {
                continue;
            }
            match repo.news_detail(item).await {
                Ok(detail) => *item = detail,
                // The items of a stored page carry no reference of the current session.
                Err(RepositoryError::StaleSelection) => return Ok(true),
                Err(error) => return Err(error),
            }
        }
        Ok(false)
    }
    let unnamed = |news: &core::News| {
        news.modes
            .iter()
            .filter(|mode| mode.kind == Some(0))
            .flat_map(|mode| &mode.items)
            .any(|item| item.is_survey && item.details.is_none())
    };
    // A page that could not be refreshed is shown as stored, surveys included.
    if mode == ReadMode::CacheOnly || fetched.refresh_error.is_some() || !unnamed(&fetched.data) {
        return Ok(fetched);
    }
    if complete(repo, &mut fetched.data)
        .await
        .map_err(repo_error)?
    {
        match repo.refresh_news().await {
            Ok(refreshed) => {
                fetched = refreshed;
                complete(repo, &mut fetched.data)
                    .await
                    .map_err(repo_error)?;
            }
            Err(error) => fetched.refresh_error = Some(error.to_string()),
        }
    }
    Ok(fetched)
}

/// The assignments a durable ID may name, read again for the current session:
/// those of the window around the school date, or else those of the home page.
async fn current_homework(
    repo: &Repository,
    today: NaiveDate,
    id: &str,
) -> Result<Vec<core::Homework>, ProviderError> {
    let (from, to) = homework_range(today);
    let rows = repo
        .refresh_homework(from, to)
        .await
        .map_err(repo_error)?
        .data;
    if rows.iter().any(|row| mapping::homework_id(row) == id) {
        return Ok(rows);
    }
    Ok(repo.refresh_home().await.map_err(repo_error)?.data.homework)
}

/// The discussion a durable ID names, read again for the current session.
async fn current_discussion(
    repo: &Repository,
    id: &str,
) -> Result<core::Discussion, ProviderError> {
    let rows = repo
        .refresh_discussions(false)
        .await
        .map_err(repo_error)?
        .data
        .rows;
    Ok(unique(&rows, |row| mapping::discussion_id(row) == id)?.clone())
}

async fn lesson_source(
    repo: &Repository,
    mode: ReadMode,
    source: &str,
    date: NaiveDate,
) -> Result<core::Timetable, RepositoryError> {
    match source {
        "home" => {
            let home = if mode == ReadMode::CacheOnly {
                repo.home().await
            } else {
                repo.refresh_home().await
            }?;
            Ok(home.data.timetable)
        }
        "timetable" => {
            let first = super::super::timetable::monday(date);
            let last = first.checked_add_days(Days::new(6)).unwrap_or(date);
            let table = if mode == ReadMode::CacheOnly {
                repo.timetable_range(first, last).await
            } else {
                repo.refresh_timetable_range(first, last).await
            }?;
            Ok(table.data)
        }
        _ => Err(RepositoryError::Missing("lesson source")),
    }
}

/// Projects what a read fetched, with the state of its copy: fresh, or kept
/// after a failed refresh with the cause of that failure.
pub(super) fn projected<T>(
    fetched: Fetched<T>,
    mode: ReadMode,
    project: impl FnOnce(T) -> SchoolResource,
) -> Resource<SchoolResource> {
    let freshness = if let Some(error) = fetched.refresh_error {
        let cause = if error.starts_with("network error:")
            || error.starts_with("HTTP 5")
            || error == "this account is offline"
        {
            ProviderError::Offline
        } else {
            ProviderError::Unavailable
        };
        Freshness::Stale {
            fetched_at: fetched.fetched_at,
            cause: Some(cause),
        }
    } else if mode == ReadMode::CacheOnly || matches!(fetched.freshness, CacheFreshness::Stale(_)) {
        Freshness::Cached {
            fetched_at: fetched.fetched_at,
        }
    } else {
        Freshness::Fresh
    };
    Resource {
        data: project(fetched.data),
        freshness,
    }
}

fn unique<T>(items: &[T], predicate: impl Fn(&T) -> bool) -> Result<&T, ProviderError> {
    let mut matches = items.iter().filter(|row| predicate(row));
    matches
        .next()
        .filter(|_| matches.next().is_none())
        .ok_or(ProviderError::Unavailable)
}

/// Longest file name the file systems of the supported platforms accept,
/// in bytes.
const MAX_FILE_NAME_BYTES: usize = 255;

/// The name a download goes under: the one the instance gives, cut to what
/// the file system accepts when it is longer, with its extension kept since
/// it tells the type of the file.
pub(super) fn cache_name(name: &str) -> String {
    if name.len() <= MAX_FILE_NAME_BYTES {
        return name.to_owned();
    }
    let (stem, dot, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, ".", extension),
        _ => (name, "", ""),
    };
    if dot.len() + extension.len() >= MAX_FILE_NAME_BYTES {
        // The extension alone fills the name: nothing of a stem fits.
        let mut end = MAX_FILE_NAME_BYTES;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        return name[..end].to_owned();
    }
    let mut end = MAX_FILE_NAME_BYTES - (dot.len() + extension.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{dot}{extension}", &stem[..end])
}

/// Writes a download under its own name where the platform hands files to
/// other applications. Only this application may read it: the name comes
/// from the instance and, on a desktop, the directory is not private.
fn save_download(
    services: &dyn Services,
    name: &str,
    bytes: &[u8],
) -> Result<PathBuf, ProviderError> {
    let path = services.cache_file_path(&cache_name(name));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // A copy of an earlier download gives way to the new one.
    let _ = std::fs::remove_file(&path);
    let saved = options
        .open(&path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, bytes));
    saved.map_err(|error| {
        log::warn!("could not save a download: {error}");
        ProviderError::Unavailable
    })?;
    Ok(path)
}
