//! CLI for live account access and offline playback of captured PRONOTE payloads.

mod live;

use std::{
    fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{anyhow, bail, ensure, Context, Result};
use chrono::{Local, NaiveDate};
use clap::{Parser, Subcommand, ValueEnum};
use pronote_core::{
    accounts::{Account, AccountManager, Credential},
    api::PronoteApi,
    fixtures::FixtureApi,
    model::{MessageDraft, Reference},
    repository::{school_week, PeriodSelection, Repository},
};
use pronote_protocol::Space;
use pronote_store::{Cache, SecretStore, SqliteCache};
use serde::Serialize;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Replay responses from a fixture root or its demo subdirectory.
    #[arg(long, global = true)]
    offline: Option<PathBuf>,
    /// Store CLI state in this directory. Offline runs otherwise use memory.
    #[arg(long, global = true)]
    state_dir: Option<PathBuf>,
    /// Use the given local account instead of the selected account.
    #[arg(long, global = true)]
    account: Option<String>,
    /// Space for login or fixture playback.
    #[arg(long, global = true, value_enum)]
    space: Option<MobileSpace>,
    /// Use this zero-based parent child index for the current command.
    #[arg(long, global = true)]
    child: Option<usize>,
    /// Bypass the resource cache.
    #[arg(long, global = true)]
    refresh: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum MobileSpace {
    Student,
    Parent,
}

impl From<MobileSpace> for Space {
    fn from(value: MobileSpace) -> Self {
        match value {
            MobileSpace::Student => Self::Student,
            MobileSpace::Parent => Self::Parent,
        }
    }
}

#[derive(Subcommand)]
enum AccountCommand {
    /// List saved accounts.
    List,
    /// Make this account the default.
    Select { id: String },
    /// Forget a saved account and its data.
    Remove { id: String },
    /// Save a zero-based child selection.
    SelectChild { index: usize },
}

#[derive(Subcommand)]
enum Command {
    /// Sign in and save a password account.
    Login {
        address: String,
        identifiant: String,
        /// Read the password from stdin without a prompt.
        #[arg(long)]
        password_stdin: bool,
    },
    /// Manage accounts.
    Accounts {
        #[command(subcommand)]
        command: Option<AccountCommand>,
    },
    /// Refresh the account and print detected changes.
    Sync {
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// Read the home dashboard.
    Home,
    /// Read a timetable week or an inclusive date range.
    Timetable {
        #[arg(long, conflicts_with = "from")]
        week: Option<i64>,
        #[arg(long)]
        from: Option<NaiveDate>,
        #[arg(long, requires = "from")]
        to: Option<NaiveDate>,
    },
    /// Read content for a lesson selected from a timetable date.
    LessonContent {
        /// Zero-based index of the lesson on the selected date.
        index: usize,
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// Read published lesson logs in a date range.
    LessonLog { from: NaiveDate, to: NaiveDate },
    /// Read homework due in a date range.
    Homework { from: NaiveDate, to: NaiveDate },
    /// Mark a homework row in a date range done or undone.
    SetHomeworkDone {
        from: NaiveDate,
        to: NaiveDate,
        /// Zero-based index in the homework result.
        index: usize,
        /// Pass this to mark the homework undone.
        #[arg(long)]
        undone: bool,
    },
    /// Read grades and averages.
    Grades {
        #[arg(long)]
        period: Option<usize>,
    },
    /// Read competency evaluations.
    Evaluations {
        #[arg(long)]
        period: Option<usize>,
    },
    /// Read a period report card.
    Report {
        #[arg(long)]
        period: Option<usize>,
    },
    /// Generate a report PDF and write it to the given path.
    ReportPdf {
        output: PathBuf,
        #[arg(long)]
        period: Option<usize>,
    },
    /// Read a competency report card.
    CompetencyReport {
        #[arg(long)]
        period: Option<usize>,
    },
    /// Read attendance for the year or a zero-based period.
    Absences {
        #[arg(long)]
        period: Option<usize>,
    },
    /// Read summons issued by the school.
    Convocations,
    /// Read announcements and surveys.
    News,
    /// Mark a received news item read.
    MarkNewsRead { index: usize },
    /// Read discussion and message summaries.
    Discussions {
        #[arg(long)]
        unread: bool,
    },
    /// Read the messages of a discussion.
    Messages {
        /// Zero-based index in the discussions result.
        index: usize,
    },
    /// Send a new message to a staff contact.
    SendMessage {
        /// Zero-based index in the staff result.
        staff: usize,
        subject: String,
        body: String,
    },
    /// Read menus for the week containing the given date.
    Menus {
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// Read the teaching staff.
    Staff,
    /// Read the account resource metadata.
    User,
    /// Read the account's personal information and calendar settings.
    UserInformation,
    /// Read personal information for the selected child.
    ChildInformation,
    /// Read establishment information.
    Establishments,
    /// Read the notification centre.
    Notifications,
    /// Read agenda items for a school week.
    Agenda {
        #[arg(long)]
        week: Option<i64>,
    },
    /// Read appointments.
    Appointments {
        #[arg(long)]
        include_past: bool,
    },
    /// Print the private iCalendar feed URL.
    Ical,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    let cli = Cli::parse();
    match &cli.offline {
        Some(directory) => offline(&cli, directory).await,
        None => live(&cli).await,
    }
}

async fn offline(cli: &Cli, directory: &std::path::Path) -> Result<()> {
    let space = cli.space.unwrap_or(MobileSpace::Student).into();
    ensure!(
        space == Space::Parent || cli.child.is_none(),
        "child selection requires the parent space"
    );
    let api = Arc::new(FixtureApi::open(directory, space)?);
    let mut account = Account::new(
        "Demo fixtures",
        space,
        "https://fixtures.invalid/pronote/",
        "demonstration",
    );
    // Stable across fixture runs when --state-dir is supplied.
    account.id = format!("fixture-{space}");
    account.selected_child = cli.child;
    let cache: Arc<dyn Cache> = if let Some(state) = &cli.state_dir {
        create_state_directory(state)?;
        Arc::new(SqliteCache::open(state.join("fixtures.sqlite3"))?)
    } else {
        Arc::new(SqliteCache::in_memory()?)
    };
    match &cli.command {
        Command::Login { .. } => bail!("offline fixtures do not use credentials"),
        Command::Accounts {
            command: None | Some(AccountCommand::List),
        } => print(&[account]),
        Command::Accounts { .. } => bail!("use --space and --child to select fixture accounts"),
        _ => {
            let repository = Repository::new(account, cache, api)?;
            run(cli, &repository, None).await
        }
    }
}

async fn live(cli: &Cli) -> Result<()> {
    let state = cli
        .state_dir
        .clone()
        .map_or_else(default_state_directory, Ok)?;
    create_state_directory(&state)?;
    let cache = Arc::new(SqliteCache::open(state.join("cache.sqlite3"))?);
    let manager = AccountManager::new(cache.clone(), open_secrets(&state)?);
    match &cli.command {
        Command::Login {
            address,
            identifiant,
            password_stdin,
        } => {
            let address = if address.contains("://") {
                address.clone()
            } else {
                format!("https://{address}")
            };
            let mut account = Account::new(
                identifiant,
                cli.space.unwrap_or(MobileSpace::Student).into(),
                address,
                identifiant,
            );
            account.instance_url = account.root_url()?.to_string();
            let credential = Credential::Password(read_password(*password_stdin)?);
            let (_, label) = live::connect(&account, &credential).await?;
            if !label.is_empty() {
                account.display_name = label;
            }
            print(&manager.add(account, &credential)?)
        }
        Command::Accounts { command } => match command {
            None | Some(AccountCommand::List) => print(&manager.list()?),
            Some(AccountCommand::Select { id }) => print(&manager.select(id)?),
            Some(AccountCommand::Remove { id }) => {
                manager.remove(id)?;
                print(&serde_json::json!({"removed": id}))
            }
            Some(AccountCommand::SelectChild { index }) => {
                let account = selected_account(cli, &manager)?;
                let credential = manager.credential(&account.id)?;
                let (api, _) = live::connect(&account, &credential).await?;
                let user = pronote_core::parse::user(&api.user_params().await);
                ensure!(
                    user.children.get(*index).is_some(),
                    "child index is out of range"
                );
                print(&manager.select_child(&account.id, *index)?)
            }
        },
        _ => {
            let mut account = selected_account(cli, &manager)?;
            let credential = manager.credential(&account.id)?;
            if let Some(child) = cli.child {
                ensure!(
                    account.space == Space::Parent,
                    "child selection requires the parent space"
                );
                account.selected_child = Some(child);
            }
            let api = match live::connect(&account, &credential).await {
                Ok((api, _)) => Some(Arc::new(api) as Arc<dyn PronoteApi>),
                Err(error) if !cli.refresh && !requires_session(&cli.command) => {
                    log::warn!("sign-in unavailable: {error:#}");
                    None
                }
                Err(error) => return Err(error),
            };
            let repository = match api {
                Some(api) => Repository::new(account, cache, api)?,
                None => Repository::cached_only(account, cache),
            };
            run(cli, &repository, Some(&manager)).await
        }
    }
}

fn requires_session(command: &Command) -> bool {
    matches!(
        command,
        Command::Sync { .. }
            | Command::SetHomeworkDone { .. }
            | Command::MarkNewsRead { .. }
            | Command::SendMessage { .. }
            | Command::ReportPdf { .. }
    )
}

async fn run(cli: &Cli, repository: &Repository, manager: Option<&AccountManager>) -> Result<()> {
    let date = if cli.offline.is_some() {
        NaiveDate::from_ymd_opt(2026, 9, 21).context("invalid demo date")?
    } else {
        Local::now().date_naive()
    };
    let period = |index: Option<usize>| index.map(PeriodSelection::Index).unwrap_or_default();
    macro_rules! read {
        ($method:ident, $refresh:ident $(, $arg:expr)*) => {
            if cli.refresh {
                repository.$refresh($($arg),*).await?
            } else {
                repository.$method($($arg),*).await?
            }
        };
    }
    match &cli.command {
        Command::Login { .. } | Command::Accounts { .. } => {
            bail!("account command requires an account manager")
        }
        Command::Sync { date: requested } => {
            let result = repository.sync(requested.unwrap_or(date)).await?;
            if let Some(manager) = manager.filter(|_| result.failures.is_empty()) {
                manager.record_sync(repository.account(), result.finished_at)?;
            }
            print(&result)
        }
        Command::Home => print(&read!(home, refresh_home)),
        Command::Timetable {
            week: Some(week), ..
        } => print(&read!(timetable_week, refresh_timetable_week, *week)),
        Command::Timetable { from, to, .. } => {
            let start = from.unwrap_or(date);
            print(&read!(
                timetable_range,
                refresh_timetable_range,
                start,
                to.unwrap_or(start)
            ))
        }
        Command::LessonContent {
            index,
            date: requested,
        } => {
            let date = requested.unwrap_or(date);
            let timetable = repository.refresh_timetable_range(date, date).await?;
            let reference = timetable
                .data
                .lessons
                .get(*index)
                .and_then(|lesson| lesson.log.as_ref())
                .context("lesson index is out of range or has no lesson log")?;
            print(&read!(lesson_content, refresh_lesson_content, reference))
        }
        Command::LessonLog { from, to } => {
            print(&read!(lesson_log, refresh_lesson_log, *from, *to))
        }
        Command::Homework { from, to } => print(&read!(homework, refresh_homework, *from, *to)),
        Command::SetHomeworkDone {
            from,
            to,
            index,
            undone,
        } => {
            let items = repository.refresh_homework(*from, *to).await?;
            let task = items
                .data
                .get(*index)
                .context("homework index is out of range")?;
            repository.set_homework_done(task, !undone).await?;
            print(&repository.refresh_homework(*from, *to).await?)
        }
        Command::Grades { period: index } => print(&read!(grades, refresh_grades, period(*index))),
        Command::Evaluations { period: index } => {
            print(&read!(evaluations, refresh_evaluations, period(*index)))
        }
        Command::Report { period: index } => {
            print(&read!(report_card, refresh_report_card, period(*index)))
        }
        Command::ReportPdf {
            output,
            period: index,
        } => {
            let bytes = repository.report_pdf(period(*index)).await?;
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)?
                .write_all(&bytes)?;
            print(&serde_json::json!({"file": output, "bytes": bytes.len()}))
        }
        Command::CompetencyReport { period: index } => print(&read!(
            competency_report,
            refresh_competency_report,
            period(*index)
        )),
        Command::Absences {
            period: Some(index),
        } => print(&read!(absences, refresh_absences, period(Some(*index)))),
        Command::Absences { period: None } => {
            print(&read!(absences_for_year, refresh_absences_for_year))
        }
        Command::Convocations => print(&read!(convocations, refresh_convocations)),
        Command::News => print(&read!(news, refresh_news)),
        Command::MarkNewsRead { index } => {
            let news = repository.refresh_news().await?;
            let item = news
                .data
                .modes
                .iter()
                .filter(|mode| mode.kind.unwrap_or_default() == 0)
                .flat_map(|mode| &mode.items)
                .nth(*index)
                .context("news index is out of range")?;
            repository.mark_news_read(item).await?;
            print(&repository.refresh_news().await?)
        }
        Command::Discussions { unread } => print(&read!(discussions, refresh_discussions, *unread)),
        Command::Messages { index } => {
            let rows = repository.refresh_discussions(false).await?;
            let discussion = rows
                .data
                .rows
                .get(*index)
                .context("discussion index is out of range")?;
            print(&read!(messages, refresh_messages, discussion))
        }
        Command::SendMessage {
            staff,
            subject,
            body,
        } => {
            let contacts = repository.refresh_teaching_staff().await?;
            let recipient: Reference = contacts
                .data
                .get(*staff)
                .context("staff index is out of range")?
                .teacher
                .reference
                .clone();
            repository
                .send_message(&MessageDraft {
                    subject: subject.clone(),
                    body: body.clone(),
                    recipients: vec![recipient],
                    ..MessageDraft::default()
                })
                .await?;
            print(&serde_json::json!({"sent": true}))
        }
        Command::Menus { date: requested } => {
            print(&read!(menus, refresh_menus, requested.unwrap_or(date)))
        }
        Command::Staff => print(&read!(teaching_staff, refresh_teaching_staff)),
        Command::User => print(&read!(user, refresh_user)),
        Command::UserInformation => print(&read!(user_information, refresh_user_information)),
        Command::ChildInformation => print(&read!(child_information, refresh_child_information)),
        Command::Establishments => print(&read!(establishments, refresh_establishments)),
        Command::Notifications => print(&read!(notification_centre, refresh_notification_centre)),
        Command::Agenda { week } => {
            let week = match week {
                Some(week) => *week,
                None if cli.offline.is_some() => 4,
                None => school_week(&repository.instance_params().await?, date)?,
            };
            print(&read!(agenda, refresh_agenda, week))
        }
        Command::Appointments { include_past } => {
            print(&read!(appointments, refresh_appointments, *include_past))
        }
        Command::Ical => print(&read!(ical_link, refresh_ical_link)),
    }
}

fn selected_account(cli: &Cli, manager: &AccountManager) -> Result<Account> {
    if let Some(id) = &cli.account {
        Ok(manager.get(id)?)
    } else {
        manager
            .selected()?
            .context("no saved account. Run pronote-cli login first")
    }
}

fn print(value: &impl Serialize) -> Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, value)?;
    writeln!(output)?;
    Ok(())
}

fn default_state_directory() -> Result<PathBuf> {
    if let Some(state) = std::env::var_os("XDG_STATE_HOME").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(state).join("rustnote"));
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/state/rustnote"))
        .ok_or_else(|| anyhow!("state directory unavailable. Pass --state-dir"))
}

fn create_state_directory(path: &std::path::Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    Ok(())
}

#[cfg(all(unix, not(target_os = "android")))]
fn open_secrets(state: &std::path::Path) -> Result<Arc<dyn SecretStore>> {
    Ok(Arc::new(pronote_store::FileSecretStore::open(
        state.join("credentials.json"),
    )?))
}

#[cfg(not(all(unix, not(target_os = "android"))))]
fn open_secrets(_state: &std::path::Path) -> Result<Arc<dyn SecretStore>> {
    bail!("live account storage requires a Unix desktop")
}

fn read_password(from_stdin: bool) -> Result<String> {
    if from_stdin || !io::stdin().is_terminal() {
        return read_password_line();
    }
    prompt_password()
}

fn read_password_line() -> Result<String> {
    let mut password = String::new();
    ensure!(
        io::stdin().read_line(&mut password)? != 0,
        "missing password on stdin"
    );
    if password.ends_with('\n') {
        password.pop();
        if password.ends_with('\r') {
            password.pop();
        }
    }
    Ok(password)
}

#[cfg(unix)]
fn prompt_password() -> Result<String> {
    use std::process::{Command, Stdio};

    struct Restore(String);

    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = Command::new("stty")
                .arg(&self.0)
                .stdin(Stdio::inherit())
                .status();
        }
    }

    let state = Command::new("stty")
        .arg("-g")
        .stdin(Stdio::inherit())
        .output()?;
    ensure!(
        state.status.success(),
        "cannot read terminal settings. Use --password-stdin"
    );
    let restore = Restore(String::from_utf8(state.stdout)?.trim().to_owned());
    ensure!(
        Command::new("stty").arg("-echo").status()?.success(),
        "cannot hide terminal input"
    );
    eprint!("Password: ");
    io::stderr().flush()?;
    let result = read_password_line();
    drop(restore);
    eprintln!();
    result
}

#[cfg(not(unix))]
fn prompt_password() -> Result<String> {
    bail!("interactive password prompts require a Unix terminal. Use --password-stdin")
}
