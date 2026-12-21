//! Production accounts and scoped repositories shared with the sync worker.

mod mapping;
mod reads;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, RwLock},
    time::{Duration, Instant},
};

use chrono::{DateTime, Local, NaiveDateTime, Utc};
use pronote_core::{
    accounts::{Account, AccountError, AccountManager, Credential},
    api::{PronoteApi, SessionApi},
    model as core, parse,
    repository::{Repository, RepositoryError},
};
use pronote_protocol::{
    auth::{decrypt_qr_code, QrCode},
    discovery::{instance_info, InstanceInfo},
    ent::{HandoffError, MobileEnrollment, ENROLLMENT_WINDOW},
    session::{instance_root, SessionOptions},
    transport::{ReqwestTransportBuilder, Transport, DEFAULT_USER_AGENT},
    Error, Session, SessionConfig, Space,
};
use pronote_store::{Cache, MemorySecretStore, SecretStore, SqliteCache};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{model::*, provider::*};
use crate::platform::{
    saved_sign_in, PortalCookie, PortalFailure, PortalSession, PortalSignIn, Services,
};

const UUID_KEY: &str = "ui/application-uuid";
const DEMO_ADDRESS: &str = "https://demo.index-education.net/pronote/mobile.eleve.html";
/// How long the browser stays open after the enrollment cookies end. A
/// return to the espace in the last seconds before they end still lets the
/// web client of the instance authenticate.
pub(super) const PORTAL_GRACE: Duration = Duration::from_secs(20);
/// Time the interface gives a portal sign-in: the window of the browser,
/// twice, since a window the system creates again runs the transaction a
/// second time, then a minute for the sign-in with the token that follows.
pub(super) const PORTAL_TIME: Duration = ENROLLMENT_WINDOW
    .saturating_add(PORTAL_GRACE)
    .saturating_mul(2)
    .saturating_add(Duration::from_secs(60));
/// `SessionApi` sends a selection or a change once, on the session that
/// supplied its references, so the interface can offer the writes below.
const ONE_SHOT_AVAILABLE: bool = true;
/// The data layer resolves attachment references of the current session
/// into authenticated download URLs.
const ATTACHMENT_AVAILABLE: bool = true;

type TransportFactory = dyn Fn() -> Result<Arc<dyn Transport>, Error> + Send + Sync;

#[derive(Clone)]
pub(super) struct LiveProvider(Arc<Inner>);

struct Inner {
    services: Arc<dyn Services>,
    transport: Box<TransportFactory>,
    demo: bool,
    stores: OnceLock<Result<Arc<Stores>, ProviderError>>,
    clock: RwLock<HashMap<String, SchoolClock>>,
    roster: RwLock<HashMap<String, SavedRoster>>,
    /// The last user of each signed-in account. It lets the startup record
    /// name the selected child without waiting for the connection, which a
    /// read holds across its requests.
    users: RwLock<HashMap<String, Arc<core::User>>>,
    connections: Mutex<HashMap<String, Arc<tokio::sync::Mutex<Connection>>>>,
    enroll: Mutex<()>,
    /// The platform has the in-app browser of a portal sign-in.
    portal: bool,
    /// How long the interface waits for a sign-in before it reports a
    /// timeout. The replays shorten them.
    sign_in_time: Duration,
    portal_time: Duration,
}

struct Stores {
    cache: Arc<dyn Cache>,
    secrets: Arc<dyn SecretStore>,
    accounts: AccountManager,
}

#[derive(Default)]
struct Connection {
    signed: Option<SignedIn>,
    /// The account is a session the user chose not to keep, which has no
    /// entry in the account index and cannot be opened again once it ends.
    temporary: bool,
    failure: Option<(Instant, ProviderError)>,
}

struct SignedIn {
    api: Arc<dyn PronoteApi>,
    user: core::User,
    cache: Arc<dyn Cache>,
    roster: SavedRoster,
    repositories: HashMap<String, Arc<Repository>>,
    temporary: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct SavedRoster {
    client: ClientInfo,
    members: Vec<Account>,
    clock: Option<(NaiveDateTime, DateTime<Utc>)>,
}

impl SavedRoster {
    fn account(&self, scope: &Scope) -> Option<&Account> {
        (self.client.id == scope.account
            && self
                .client
                .children
                .iter()
                .any(|child| child.id == scope.child))
        .then(|| self.members.iter().find(|row| child_id(row) == scope.child))
        .flatten()
    }
}

fn child_id(account: &Account) -> String {
    account
        .child_identity
        .as_ref()
        .map_or_else(|| "student".into(), |child| child.id().to_string())
}

fn roster_key(account: &str) -> String {
    format!("account/{account}/ui/roster-v1")
}

impl LiveProvider {
    pub(super) fn production(services: Arc<dyn Services>, demo: bool) -> Self {
        let demo_login = demo.then(|| Arc::new(std::sync::atomic::AtomicBool::new(false)));
        Self::new(services, demo, move || {
            let transport = ReqwestTransportBuilder::new()
                .user_agent(DEFAULT_USER_AGENT)
                .accept_language(pronote_i18n::accept_language())
                .connect_timeout(Some(Duration::from_secs(8)))
                .timeout(Some(Duration::from_secs(12)))
                .build()?;
            Ok(Arc::new(AppTransport {
                transport,
                demo_login: demo_login.clone(),
            }))
        })
    }

    fn new(
        services: Arc<dyn Services>,
        demo: bool,
        transport: impl Fn() -> Result<Arc<dyn Transport>, Error> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Inner {
            services,
            transport: Box::new(transport),
            demo,
            stores: OnceLock::new(),
            clock: RwLock::default(),
            roster: RwLock::default(),
            users: RwLock::default(),
            connections: Mutex::default(),
            enroll: Mutex::default(),
            portal: cfg!(target_os = "android"),
            sign_in_time: SIGN_IN_TIME,
            portal_time: PORTAL_TIME,
        }))
    }

    async fn stores(&self) -> Result<Arc<Stores>, ProviderError> {
        let this = self.clone();
        blocking(move || {
            this.0
                .stores
                .get_or_init(|| {
                    let (cache, secrets): (Arc<dyn Cache>, Arc<dyn SecretStore>) = if this.0.demo {
                        (
                            Arc::new(SqliteCache::in_memory().map_err(store_error)?),
                            Arc::new(MemorySecretStore::default()),
                        )
                    } else {
                        (
                            this.0.services.cache().map_err(store_error)?,
                            this.0.services.secret_store(),
                        )
                    };
                    let accounts = AccountManager::new(cache.clone(), secrets.clone());
                    Ok(Arc::new(Stores {
                        cache,
                        secrets,
                        accounts,
                    }))
                })
                .clone()
        })
        .await
    }

    /// Drops what the provider keeps for an account: its session, its
    /// roster, its user and its clock.
    fn forget(&self, id: &str) {
        self.0
            .connections
            .lock()
            .expect("connection map")
            .remove(id);
        self.0.roster.write().expect("account roster").remove(id);
        self.0.users.write().expect("signed-in users").remove(id);
        self.0.clock.write().expect("school clocks").remove(id);
    }

    fn connection(&self, account: &str) -> Arc<tokio::sync::Mutex<Connection>> {
        self.0
            .connections
            .lock()
            .expect("connection map")
            .entry(account.to_owned())
            .or_default()
            .clone()
    }

    async fn signed<'a>(
        &self,
        id: &str,
        connection: &'a mut Connection,
    ) -> Result<&'a mut SignedIn, ProviderError> {
        let temporary = connection.temporary;
        let stores = self.stores().await?;
        let account = if temporary {
            None
        } else {
            let stores = stores.clone();
            let id = id.to_owned();
            Some(blocking(move || stores.accounts.get(&id).map_err(account_error)).await?)
        };
        if connection
            .signed
            .as_ref()
            .is_some_and(|row| row.api.generation() != 0)
        {
            connection.signed = None;
        }
        if connection.signed.is_none() {
            if let Some((when, error)) = connection.failure {
                if when.elapsed() < Duration::from_secs(15) {
                    return Err(error);
                }
            }
            let account = account.ok_or(ProviderError::Unavailable)?;
            let result = self.restore(stores, account).await;
            match result {
                Ok(value) => {
                    connection.signed = Some(value);
                    connection.failure = None;
                }
                Err(error) => {
                    connection.failure = Some((Instant::now(), error));
                    return Err(error);
                }
            }
        }
        connection.signed.as_mut().ok_or(ProviderError::Unavailable)
    }

    async fn restore(
        &self,
        stores: Arc<Stores>,
        account: Account,
    ) -> Result<SignedIn, ProviderError> {
        let guard = saved_sign_in::LOCK.lock().await;
        if let Some(error) =
            saved_sign_in::paused(stores.cache.as_ref(), &account).map_err(store_error)?
        {
            return Err(saved_login_error(error));
        }
        let credential = blocking({
            let stores = stores.clone();
            let id = account.id.clone();
            move || {
                stores
                    .accounts
                    .credential(&id)
                    .map_err(|error| match error {
                        AccountError::MissingCredential(_) => ProviderError::SignInRequired,
                        other => account_error(other),
                    })
            }
        })
        .await?;
        let bypass = matches!(credential, Credential::MobileToken { .. });
        let (session, clock) = match self.restore_session(&account, &credential, bypass).await {
            Ok(opened) => opened,
            Err(error) => {
                if let Err(storage) =
                    saved_sign_in::record_failure(stores.cache.as_ref(), &account, &error)
                {
                    log::warn!("Could not save the sign-in pause: {storage}");
                }
                return Err(saved_login_error(error));
            }
        };
        let rotated = saved_sign_in::rotated_token(&session, &credential);
        saved_sign_in::finish(
            &stores.accounts,
            stores.cache.as_ref(),
            &account,
            rotated.as_ref(),
        )
        .map_err(account_error)?;
        drop(guard);
        self.finish_sign_in(stores, account, session, clock, None, true)
            .await
    }

    async fn restore_session(
        &self,
        account: &Account,
        credential: &Credential,
        bypass: bool,
    ) -> Result<(Session, Option<SchoolClock>), Error> {
        let (mut session, clock) = self.open_session(account, bypass).await?;
        let info = session
            .login(&account.protocol_credentials(credential))
            .await?;
        if info.needs_pin {
            return Err(Error::PinRequired);
        }
        Ok((session, clock))
    }

    async fn open(
        &self,
        account: &Account,
        bypass: bool,
    ) -> Result<(Session, Option<SchoolClock>), ProviderError> {
        self.open_session(account, bypass)
            .await
            .map_err(instance_error)
    }

    async fn open_session(
        &self,
        account: &Account,
        bypass: bool,
    ) -> Result<(Session, Option<SchoolClock>), Error> {
        let url = account
            .mobile_url()
            .map_err(|_| Error::Protocol("invalid account address".into()))?;
        if url.scheme() != "https" {
            return Err(Error::UnsafeDestination);
        }
        let transport = (self.0.transport)()?;
        let config = SessionConfig {
            url,
            space: account.space,
            mobile: true,
            user_agent: DEFAULT_USER_AGENT.into(),
            accept_language: pronote_i18n::accept_language(),
            transport,
        };
        let session = if bypass {
            Session::open_with(
                config,
                &SessionOptions {
                    bypass_cas: true,
                    ..SessionOptions::default()
                },
            )
            .await
        } else {
            Session::open(config).await
        }?;
        let major = session
            .params()
            .version
            .as_deref()
            .and_then(|version| version.split('.').next())
            .and_then(|major| major.parse::<u32>().ok());
        if session.attributes().space != account.space.mobile_genre()
            || major.is_some_and(|version| version < 2026)
        {
            return Err(Error::Protocol(
                "unsupported instance version or space".into(),
            ));
        }
        let clock = SchoolClock::from_instance(session.params(), Instant::now());
        Ok((session, clock))
    }

    async fn finish_sign_in(
        &self,
        stores: Arc<Stores>,
        mut account: Account,
        session: Session,
        clock: Option<SchoolClock>,
        credential: Option<Credential>,
        remember: bool,
    ) -> Result<SignedIn, ProviderError> {
        let user = parse::user(session.user_params());
        let resource = user.account.as_ref().ok_or(ProviderError::Unavailable)?;
        if resource.reference.label.trim().is_empty() {
            return Err(ProviderError::Unavailable);
        }
        account.display_name = resource.reference.label.trim().into();
        let school = resource
            .school
            .as_ref()
            .map(|row| row.label.trim().to_owned())
            .filter(|value| !value.is_empty())
            .or_else(|| {
                user.establishments
                    .first()
                    .map(|school| school.reference.label.trim().to_owned())
            })
            .unwrap_or_default();
        let space = account.space;
        let api = SessionApi::new(session, space);
        let api: Arc<dyn PronoteApi> = Arc::new(if remember {
            api.without_reconnect()
        } else {
            api
        });
        let cache = if remember {
            stores.cache.clone()
        } else {
            blocking(|| {
                SqliteCache::in_memory()
                    .map(|cache| Arc::new(cache) as Arc<dyn Cache>)
                    .map_err(store_error)
            })
            .await?
        };
        let capabilities = Repository::new(account.clone(), cache.clone(), api.clone())
            .map_err(repo_error)?
            .capabilities()
            .await
            .map_err(repo_error)?;
        let access = access(&capabilities, space, !self.0.demo, &user);
        let stored_clock = clock
            .as_ref()
            .map(|clock| (clock.at(Instant::now()), Utc::now()));
        let mut client = ClientInfo {
            id: account.id.clone(),
            name: account.display_name.clone(),
            establishment: school,
            login: Some(account.login.clone()),
            parent: space == Space::Parent,
            children: Vec::new(),
        };
        let roster = blocking({
            let this = self.clone();
            let user = user.clone();
            let cache = cache.clone();
            move || {
                // Sign-ins save one at a time. A retry that crossed a sign-in
                // the interface gave up on finds the account that one saved.
                let _enrolling = this.0.enroll.lock().expect("application UUID");
                let manual_sign_in = credential.is_some();
                let (mut account, credential) =
                    saved_account(stores.clone(), account, credential, remember)?;
                client.id = account.id.clone();
                let new_account = credential.is_some();
                // Give a newly enrolled parent all durable identities in the
                // account index before publishing the corresponding UI roster.
                if space == Space::Parent && new_account {
                    for index in 0..user.children.len() {
                        let _ = account.choose_child(&user, index);
                    }
                    account.child_identity = None;
                }
                if remember {
                    if let Some(credential) = credential {
                        account = stores
                            .accounts
                            .add(account, &credential)
                            .map_err(account_error)?;
                    }
                    if manual_sign_in {
                        saved_sign_in::clear(cache.as_ref(), &account).map_err(store_error)?;
                    }
                }
                let mut members = Vec::new();
                if space == Space::Parent {
                    for (index, child) in user.children.iter().enumerate() {
                        let member = if remember {
                            stores.accounts.account_for_child(&account.id, &user, index)
                        } else {
                            account.choose_child(&user, index).map(|()| account.clone())
                        };
                        match member {
                            Ok(member) => {
                                client.children.push(student(
                                    child,
                                    child_id(&member),
                                    access.clone(),
                                ));
                                members.push(member);
                            }
                            Err(AccountError::ReselectChild) => {}
                            Err(error) => return Err(account_error(error)),
                        }
                    }
                } else if let Some(student_row) = user.account.as_ref() {
                    client
                        .children
                        .push(student(student_row, child_id(&account), access));
                    members.push(account);
                }
                let roster = SavedRoster {
                    client,
                    members,
                    clock: stored_clock,
                };
                if remember {
                    save_json(cache.as_ref(), &roster_key(&roster.client.id), &roster)?;
                }
                Ok(roster)
            }
        })
        .await?;
        self.0
            .users
            .write()
            .expect("signed-in users")
            .insert(roster.client.id.clone(), Arc::new(user.clone()));
        self.update_roster(roster.clone(), clock);
        Ok(SignedIn {
            api,
            user,
            cache,
            roster,
            repositories: HashMap::new(),
            temporary: !remember,
        })
    }

    fn update_roster(&self, roster: SavedRoster, clock: Option<SchoolClock>) {
        if let Some(clock) = clock.or_else(|| {
            roster
                .clock
                .map(|(school, utc)| SchoolClock::restored(school, utc))
        }) {
            self.0
                .clock
                .write()
                .expect("school clocks")
                .insert(roster.client.id.clone(), clock);
        }
        self.0
            .roster
            .write()
            .expect("account roster")
            .insert(roster.client.id.clone(), roster);
    }

    async fn account_list(&self) -> Result<Vec<ClientInfo>, ProviderError> {
        let stores = self.stores().await?;
        let accounts = blocking(move || {
            stores
                .accounts
                .list()
                .map_err(account_error)?
                .into_iter()
                .map(|account| {
                    let stored = load_json(stores.cache.as_ref(), &roster_key(&account.id))?;
                    Ok((account, stored))
                })
                .collect::<Result<Vec<(Account, Option<SavedRoster>)>, _>>()
        })
        .await?;
        let mut clients = Vec::with_capacity(accounts.len());
        for (account, roster) in accounts {
            if let Some(roster) = roster.filter(|roster| roster.client.id == account.id) {
                clients.push(roster.client.clone());
                self.update_roster(roster, None);
            } else {
                clients.push(ClientInfo {
                    id: account.id,
                    name: account.display_name,
                    establishment: String::new(),
                    login: Some(account.login),
                    parent: account.space == Space::Parent,
                    children: Vec::new(),
                });
            }
        }
        Ok(clients)
    }

    async fn connect_password(
        &self,
        input: Credentials,
        demo: bool,
    ) -> Result<ClientInfo, ProviderError> {
        let space = if input.parent {
            Space::Parent
        } else {
            Space::Student
        };
        let stores = self.stores().await?;
        let account = Account::new("", space, input.address, input.username.trim());
        if !demo
            && !self
                .spaces(account.instance_url.clone())
                .await?
                .direct
                .contains(&input.parent)
        {
            return Err(ProviderError::Unsupported);
        }
        let credential = Credential::Password(input.password);
        let (mut session, clock) = self.open(&account, false).await?;
        let info = session
            .login(&account.protocol_credentials(&credential))
            .await
            .map_err(login_error)?;
        if info.needs_pin {
            return Err(ProviderError::Unsupported);
        }
        let guard = saved_sign_in::LOCK.lock().await;
        self.enroll(
            stores,
            account,
            (session, clock),
            credential,
            input.remember,
            guard,
        )
        .await
    }

    async fn spaces(&self, address: String) -> Result<SignInSpaces, ProviderError> {
        self.instance(&address).await.map(|(_, spaces)| spaces)
    }

    /// What the information file of the instance at `address` says, and the
    /// spaces it offers for a sign-in.
    async fn instance(&self, address: &str) -> Result<(InstanceInfo, SignInSpaces), ProviderError> {
        let url = parse_address(address)?;
        let transport = (self.0.transport)().map_err(protocol_error)?;
        let info = instance_info(transport.as_ref(), &url)
            .await
            .map_err(instance_error)?;
        // 2026 is the first version covered by the current mobile contracts.
        if info.version.first().is_none_or(|version| *version < 2026) {
            return Err(ProviderError::InstanceVersion);
        }
        let mut spaces = SignInSpaces::default();
        for space in [Space::Student, Space::Parent] {
            let Some(entry) = info.spaces.iter().find(|entry| {
                entry.genre == space.mobile_genre() && entry.page == space.page(true)
            }) else {
                continue;
            };
            let parent = space == Space::Parent;
            if entry.delegated {
                // The portal hands over a mobile token only with the
                // validation token the instance publishes for it.
                if info.cas_token.is_some() {
                    spaces.delegated.push(parent);
                }
            } else if info.cas_url.is_none() {
                spaces.direct.push(parent);
            }
        }
        if spaces.is_empty() {
            return Err(ProviderError::DelegatedSignIn);
        }
        Ok((info, spaces))
    }

    /// The stable identifier of this application on the device, created on
    /// first use. Every mobile enrollment sends it, and every later token
    /// sign-in names it again.
    async fn application_uuid(&self, stores: Arc<Stores>) -> Result<String, ProviderError> {
        let this = self.clone();
        blocking(move || {
            let _guard = this.0.enroll.lock().expect("application UUID");
            if let Some(uuid) = stores.secrets.try_get(UUID_KEY).map_err(store_error)? {
                return Ok(uuid);
            }
            let uuid = new_uuid();
            stores.secrets.set(UUID_KEY, &uuid).map_err(store_error)?;
            Ok(uuid)
        })
        .await
    }

    async fn qr(
        &self,
        text: String,
        pin: String,
        remember: bool,
    ) -> Result<ClientInfo, ProviderError> {
        if text.len() > 8192 || pin.len() != 4 || !pin.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ProviderError::InvalidCode);
        }
        let qr: QrCode = serde_json::from_str(&text).map_err(|_| ProviderError::InvalidCode)?;
        let url = parse_address(&qr.url)?;
        let space = url
            .path_segments()
            .and_then(Iterator::last)
            .and_then(Space::from_page)
            .filter(|space| matches!(space, Space::Student | Space::Parent))
            .ok_or(ProviderError::InstanceVersion)?;
        let (login, jeton) = decrypt_qr_code(&qr, &pin).map_err(|_| ProviderError::InvalidCode)?;
        if login.trim().is_empty()
            || jeton.trim().is_empty()
            || login.chars().chain(jeton.chars()).any(char::is_control)
        {
            return Err(ProviderError::InvalidCode);
        }
        let stores = self.stores().await?;
        let app_uuid = self.application_uuid(stores.clone()).await?;
        let account = Account::new("", space, url.to_string(), &login);
        let guard = saved_sign_in::LOCK.lock().await;
        let (mut session, clock) = self.open(&account, qr.with_login_page).await?;
        let info = session
            .login(&pronote_protocol::session::Credentials::QrCode {
                login,
                jeton,
                app_uuid: app_uuid.clone(),
                account_pin: None,
                device_name: None,
            })
            .await
            .map_err(login_error)?;
        if info.needs_pin {
            return Err(ProviderError::Unsupported);
        }
        let token = info
            .mobile_token
            .filter(|token| !token.is_empty())
            .ok_or(ProviderError::Unsupported)?;
        let credential = Credential::MobileToken {
            token,
            application_uuid: app_uuid,
        };
        self.enroll(
            stores,
            account,
            (session, clock),
            credential,
            remember,
            guard,
        )
        .await
    }

    /// Signs in to a delegated space through the school portal. The browser
    /// runs the enrollment of the espace; what it hands over is checked
    /// again here, and the token is worth an account only once the instance
    /// accepted it.
    async fn portal(
        &self,
        address: String,
        parent: bool,
        remember: bool,
    ) -> Result<ClientInfo, ProviderError> {
        let (info, spaces) = self.instance(&address).await?;
        let space = if parent {
            Space::Parent
        } else {
            Space::Student
        };
        if !spaces.delegated.contains(&parent) {
            return Err(ProviderError::DelegatedSignIn);
        }
        let cas_token = info.cas_token.ok_or(ProviderError::DelegatedSignIn)?;
        let address = parse_address(&address)?;
        let espace = instance_root(&address)
            .and_then(|root| {
                root.join(space.page(true))
                    .map_err(|error| Error::Protocol(format!("bad espace page URL: {error}")))
            })
            .map_err(|_| ProviderError::DelegatedSignIn)?;
        let stores = self.stores().await?;
        let app_uuid = self.application_uuid(stores.clone()).await?;
        let enrollment =
            MobileEnrollment::new(&espace, &cas_token, &app_uuid, pronote_i18n::locale().lcid)
                .map_err(|_| ProviderError::DelegatedSignIn)?;
        let transaction = PortalSignIn {
            cookies: enrollment
                .cookies()
                .iter()
                .map(|cookie| PortalCookie {
                    url: cookie.url.to_string(),
                    name: cookie.name.to_owned(),
                    value: cookie.value.clone(),
                    lifetime: cookie.lifetime,
                })
                .collect(),
            url: enrollment.page().to_string(),
            callback: enrollment.espace().to_string(),
            timeout: ENROLLMENT_WINDOW.saturating_add(PORTAL_GRACE),
        };
        // The browser profile holds the portal session. This side keeps the
        // token only: the cookies of the callback page are not used.
        let PortalSession { url, handoff, .. } = self.browser(transaction).await?;
        let handoff = enrollment
            .handoff(
                &Url::parse(&url).map_err(|_| ProviderError::PortalPage)?,
                &handoff,
            )
            .map_err(|error| match error {
                HandoffError::NotTheEspace => ProviderError::PortalPage,
                HandoffError::Refused => ProviderError::PortalRefused,
                HandoffError::NoToken => ProviderError::PortalNoToken,
            })?;
        let account = Account::new("", space, espace.to_string(), &handoff.login);
        let guard = saved_sign_in::LOCK.lock().await;
        let (mut session, clock) = self.open(&account, true).await?;
        let info = session
            .login(&pronote_protocol::session::Credentials::MobileToken {
                login: handoff.login,
                token: handoff.token.clone(),
                app_uuid: app_uuid.clone(),
                account_pin: None,
                device_name: None,
            })
            .await
            .map_err(|error| match error {
                // The instance took the portal sign-in and refused this
                // application: that is a refusal of the sign-in, not of a
                // password the user typed here.
                Error::Refused(_) | Error::AuthFailed(_) => ProviderError::PortalRefused,
                other => login_error(other),
            })?;
        if info.needs_pin {
            return Err(ProviderError::Unsupported);
        }
        let credential = Credential::MobileToken {
            // A token the instance replaced during the sign-in supersedes
            // the one the page exposed.
            token: info
                .mobile_token
                .filter(|token| !token.is_empty())
                .unwrap_or(handoff.token),
            application_uuid: app_uuid,
        };
        self.enroll(
            stores,
            account,
            (session, clock),
            credential,
            remember,
            guard,
        )
        .await
    }

    /// Runs a portal sign-in in the browser of the platform and waits for
    /// its outcome. The platform ends the transaction itself when the user
    /// gives up or the time is over. Each failure of the platform is a
    /// distinct outcome for the interface, and the text of a browser that
    /// could not run the transaction goes to the log alone.
    async fn browser(&self, transaction: PortalSignIn) -> Result<PortalSession, ProviderError> {
        let (send, receive) = tokio::sync::oneshot::channel();
        self.0.services.open_portal(
            transaction,
            Box::new(move |result| {
                let _ = send.send(result);
            }),
        );
        receive
            .await
            .map_err(|_| ProviderError::Unavailable)?
            .map_err(|failure| match failure {
                PortalFailure::Closed => ProviderError::PortalCancelled,
                PortalFailure::TimedOut => ProviderError::PortalTimedOut,
                PortalFailure::Unavailable => ProviderError::PortalUnavailable,
                PortalFailure::Failed(reason) => {
                    log::info!("portal sign-in: {reason}");
                    ProviderError::PortalFailed
                }
            })
    }

    async fn enroll(
        &self,
        stores: Arc<Stores>,
        account: Account,
        (session, clock): (Session, Option<SchoolClock>),
        credential: Credential,
        remember: bool,
        guard: tokio::sync::MutexGuard<'_, ()>,
    ) -> Result<ClientInfo, ProviderError> {
        let signed = self
            .finish_sign_in(stores, account, session, clock, Some(credential), remember)
            .await?;
        drop(guard);
        let client = signed.roster.client.clone();
        let held = self.connection(&client.id);
        let mut connection = held.lock().await;
        connection.temporary = signed.temporary;
        connection.signed = Some(signed);
        connection.failure = None;
        drop(connection);
        if remember && !self.0.demo {
            let startup = self.startup().await.unwrap_or_default();
            if let Err(error) = self
                .0
                .services
                .schedule_background_sync(startup.sync_interval())
            {
                log::warn!("Could not schedule background sync: {error}");
            }
        }
        Ok(client)
    }
}

impl SignedIn {
    fn repository(&mut self, scope: &Scope) -> Result<Arc<Repository>, ProviderError> {
        if let Some(repository) = self.repositories.get(&scope.child) {
            return Ok(repository.clone());
        }
        let account = self.roster.account(scope).ok_or(ProviderError::Forbidden)?;
        if let Some(child) = &account.child_identity {
            child.resolve(&self.user).map_err(account_error)?;
        }
        let repository = Arc::new(
            Repository::new(account.clone(), self.cache.clone(), self.api.clone())
                .map_err(repo_error)?,
        );
        self.repositories
            .insert(scope.child.clone(), repository.clone());
        Ok(repository)
    }
}

/// The account a sign-in that is remembered saves, and the credential to
/// store for it. An account saved with the same credential on the same
/// espace is that account again: it is kept, with the identities of its
/// children and its history of syncs, and nothing is stored a second time.
/// So a retry after the interface gave up on a sign-in adds no second
/// account. A credential that changed for the same login, a new password or
/// the token an instance issues again, replaces the stored one: the
/// instance accepted it, and the account keeps its record.
fn saved_account(
    stores: Arc<Stores>,
    account: Account,
    credential: Option<Credential>,
    remember: bool,
) -> Result<(Account, Option<Credential>), ProviderError> {
    let Some(kept) = credential.clone().filter(|_| remember) else {
        return Ok((account, credential));
    };
    let root = account.root_url().map_err(account_error)?.to_string();
    let saved = stores
        .accounts
        .list()
        .map_err(account_error)?
        .into_iter()
        .find(|saved| {
            saved.space == account.space
                && saved.login == account.login
                && saved.instance_url == root
        });
    match saved {
        Some(saved) => match stores.accounts.credential(&saved.id) {
            Ok(stored) if stored == kept => Ok((saved, None)),
            Ok(_) => {
                stores
                    .accounts
                    .replace_credential(&saved.id, &kept)
                    .map_err(account_error)?;
                Ok((saved, None))
            }
            // The saved account has no readable credential: it is not one
            // this sign-in can take over.
            Err(_) => Ok((account, credential)),
        },
        None => Ok((account, credential)),
    }
}

fn student(row: &core::Resource, id: String, access: Capabilities) -> Student {
    Student {
        id,
        name: row.reference.label.trim().into(),
        class_name: row
            .class
            .as_ref()
            .map(|class| class.reference.label.trim().to_owned())
            .unwrap_or_default(),
        birthday: None,
        email: String::new(),
        address: String::new(),
        ical_url: String::new(),
        access,
    }
}

/// Tabs, files and writes the account may use. `allow_writes` is false for the
/// read-only demonstration sign-in.
fn access(
    capabilities: &pronote_core::repository::Capabilities,
    space: Space,
    allow_writes: bool,
    user: &core::User,
) -> Capabilities {
    let mut tabs: std::collections::HashSet<_> = [
        ("timetable", 16),
        ("homework", 88),
        ("grades", 198),
        ("skills", 201),
        ("reports", 13),
        ("attendance", 19),
        ("messages", 131),
        ("news", 8),
        ("menus", 10),
        ("teachers", 37),
        ("agenda", 9),
        ("lesson-log", 89),
        ("contents-resources", 89),
        ("documents", 148),
        ("digital-textbooks", 250),
        ("pedagogical-forums", 275),
    ]
    .into_iter()
    .filter(|(_, tab)| capabilities.allows(*tab))
    .map(|(page, _)| page.into())
    .collect();
    tabs.insert("identity".into());
    let mut access = Capabilities {
        tabs,
        // Attachments and reports open on every platform: Android serves
        // the downloads of the cache to other applications.
        files: capabilities.allows(13) || ATTACHMENT_AVAILABLE,
        ..Capabilities::default()
    };
    if allow_writes && ONE_SHOT_AVAILABLE {
        // The repository marks homework as done from the student space only.
        if space == Space::Student && capabilities.allows(88) {
            access.writes.insert(WriteKind::Homework);
        }
        // Wherever the news can be read, opening an item marks it read and
        // answering its survey records the answer.
        if capabilities.allows(8) {
            access.writes.insert(WriteKind::ReadNews);
            access.writes.insert(WriteKind::Vote);
        }
        // Opening a thread marks it read wherever the inbox can be read,
        // which the messaging right of the session decides.
        if capabilities.allows(131) {
            access.writes.insert(WriteKind::ReadThread);
        }
        // A new message goes to teachers or to the staff; the right to write
        // to either is published with the account, not with the inbox.
        let may_send = ["AvecDiscussionProfesseurs", "AvecDiscussionPersonnels"]
            .iter()
            .any(|right| user.permissions[*right].as_bool() == Some(true));
        if may_send && capabilities.allows(131) {
            access.writes.insert(WriteKind::Send);
        }
    }
    access
}

fn new_uuid() -> String {
    let mut bytes = pronote_protocol::crypto::random_bytes(16);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = pronote_protocol::crypto::hex_lower(&bytes);
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

struct AppTransport {
    transport: pronote_protocol::transport::ReqwestTransport,
    demo_login: Option<Arc<std::sync::atomic::AtomicBool>>,
}

impl Transport for AppTransport {
    fn request<'life0, 'async_trait>(
        &'life0 self,
        mut request: pronote_protocol::transport::Request,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<pronote_protocol::transport::Response, Error>>
                + Send
                + 'async_trait,
        >,
    >
    where
        'life0: 'async_trait,
    {
        Box::pin(async move {
            if self.demo_login.as_ref().is_some_and(|used| {
                serde_json::from_slice::<serde_json::Value>(&request.body)
                    .is_ok_and(|value| value["id"] == "Identification")
                    && used.swap(true, std::sync::atomic::Ordering::AcqRel)
            }) {
                return Err(Error::Unsupported("demo session already attempted".into()));
            }
            // Direct authentication and file access stay on the selected instance.
            request.follow_redirects = false;
            self.transport.request(request).await
        })
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.transport.set_cookie(url, name, value);
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.transport.cookie_header(url)
    }

    fn clear_cookies(&self) {
        self.transport.clear_cookies();
    }
}

fn parse_address(address: &str) -> Result<Url, ProviderError> {
    let url = Url::parse(address).map_err(|_| ProviderError::InstanceUnavailable)?;
    if url.scheme() != "https"
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ProviderError::Forbidden);
    }
    Ok(url)
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, ProviderError> + Send + 'static,
) -> Result<T, ProviderError> {
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|_| ProviderError::TaskFailed)?
}

fn load_json<T: serde::de::DeserializeOwned>(
    cache: &dyn Cache,
    key: &str,
) -> Result<Option<T>, ProviderError> {
    Ok(cache
        .try_get(key)
        .map_err(store_error)?
        .and_then(|(raw, _)| serde_json::from_str(&raw).ok()))
}

fn save_json(cache: &dyn Cache, key: &str, value: &impl Serialize) -> Result<(), ProviderError> {
    let raw = serde_json::to_string(value).map_err(|_| ProviderError::TaskFailed)?;
    cache
        .put(key, &raw, Utc::now().timestamp())
        .map_err(store_error)
}

fn store_error(_error: pronote_store::StoreError) -> ProviderError {
    ProviderError::Unavailable
}

fn account_error(error: AccountError) -> ProviderError {
    match error {
        AccountError::Unknown(_) | AccountError::ReselectChild | AccountError::ChildSelection => {
            ProviderError::Forbidden
        }
        AccountError::MissingCredential(_) => ProviderError::WrongCredentials,
        AccountError::Address => ProviderError::InstanceUnavailable,
        _ => ProviderError::Unavailable,
    }
}

fn protocol_error(error: Error) -> ProviderError {
    match error {
        Error::Transport(_)
        | Error::Http {
            status: 408 | 500..=599,
            ..
        } => ProviderError::Offline,
        Error::AuthFailed(_) | Error::InvalidPin => ProviderError::WrongCredentials,
        Error::IpSuspended => ProviderError::Suspended,
        Error::RateLimited(_) | Error::Http { status: 429, .. } => ProviderError::RateLimited,
        Error::Refused(_) | Error::WriteCancelled { .. } | Error::UnsafeDestination => {
            ProviderError::Forbidden
        }
        Error::Unsupported(_)
        | Error::PinRequired
        | Error::DeviceRegistrationRequired
        | Error::ReEnrollmentRequired => ProviderError::Unsupported,
        _ => ProviderError::Unavailable,
    }
}

fn instance_error(error: Error) -> ProviderError {
    match error {
        Error::Http {
            status: 301..=399 | 404 | 410,
            ..
        } => ProviderError::InstanceUnavailable,
        Error::Protocol(_) | Error::MalformedReply { .. } => ProviderError::InstanceVersion,
        other => protocol_error(other),
    }
}

fn login_error(error: Error) -> ProviderError {
    match error {
        // A handshake this client cannot decode speaks of an instance it
        // does not know. A session the instance ended, or a numbering that
        // stopped matching during the sign-in, is not that: the next
        // attempt signs in again.
        Error::Crypto(_) | Error::Protocol(_) | Error::MalformedReply { .. } => {
            ProviderError::InstanceVersion
        }
        Error::Refused(_) => ProviderError::WrongCredentials,
        other => protocol_error(other),
    }
}

fn saved_login_error(error: Error) -> ProviderError {
    if saved_sign_in::requires_sign_in(&error) {
        return ProviderError::SignInRequired;
    }
    match error {
        Error::Crypto(_) => login_error(error),
        other => instance_error(other),
    }
}

fn repo_error(error: RepositoryError) -> ProviderError {
    match &error {
        RepositoryError::Shared(error) => repo_error_ref(error),
        _ => repo_error_ref(&error),
    }
}

fn repo_error_ref(error: &RepositoryError) -> ProviderError {
    match error {
        RepositoryError::Protocol(error) => match error {
            Error::Transport(_)
            | Error::Http {
                status: 408 | 500..=599,
                ..
            } => ProviderError::Offline,
            Error::IpSuspended => ProviderError::Suspended,
            Error::RateLimited(_) | Error::Http { status: 429, .. } => ProviderError::RateLimited,
            Error::Unsupported(_)
            | Error::PinRequired
            | Error::DeviceRegistrationRequired
            | Error::ReEnrollmentRequired => ProviderError::Unsupported,
            Error::Refused(_) | Error::WriteCancelled { .. } | Error::UnsafeDestination => {
                ProviderError::Forbidden
            }
            _ => ProviderError::Unavailable,
        },
        RepositoryError::Offline => ProviderError::Offline,
        RepositoryError::Account(AccountError::ReselectChild)
        | RepositoryError::Removed
        | RepositoryError::UnavailableTab(_)
        | RepositoryError::Refused(_) => ProviderError::Forbidden,
        RepositoryError::Shared(error) => repo_error_ref(error),
        _ => ProviderError::Unavailable,
    }
}

impl DataProvider for LiveProvider {
    fn remove_account(&self, id: String) -> Request<'_, ()> {
        Box::pin(async move {
            let stores = self.stores().await?;
            // A session the user chose not to keep has no entry in the index:
            // nothing of it is saved, and only its session goes.
            let removed = blocking({
                let stores = stores.clone();
                let id = id.clone();
                move || match stores.accounts.remove(&id) {
                    Ok(()) => Ok(true),
                    Err(AccountError::Unknown(_)) => Ok(false),
                    Err(error) => Err(account_error(error)),
                }
            })
            .await?;
            self.forget(&id);
            // The periodic sync has nothing left to do without an account.
            let empty = removed
                && blocking(move || {
                    stores
                        .accounts
                        .list()
                        .map(|accounts| accounts.is_empty())
                        .map_err(account_error)
                })
                .await?;
            if empty {
                if let Err(error) = self.0.services.cancel_background_sync() {
                    log::warn!("Could not stop background sync: {error}");
                }
            }
            Ok(())
        })
    }

    fn accounts(&self) -> Request<'_, Resource<Vec<ClientInfo>>> {
        Box::pin(async {
            let mut list = self.account_list().await?;
            if self.0.demo && list.is_empty() {
                list.push(
                    self.connect_password(
                        Credentials {
                            address: DEMO_ADDRESS.into(),
                            username: "demonstration".into(),
                            password: "pronotevs".into(),
                            parent: false,
                            remember: true,
                        },
                        true,
                    )
                    .await?,
                );
            }
            Ok(Resource::fresh(list))
        })
    }

    fn refresh_account(&self, id: String) -> Request<'_, Option<ClientInfo>> {
        let this = self.clone();
        Box::pin(async move {
            tokio::spawn(async move {
                let connection = this.connection(&id);
                let mut connection = connection.lock().await;
                let signed = this.signed(&id, &mut connection).await?;
                Ok(Some(signed.roster.client.clone()))
            })
            .await
            .map_err(|_| ProviderError::TaskFailed)?
        })
    }

    fn reads_home(&self) -> bool {
        true
    }

    fn needs_identity(&self) -> bool {
        true
    }

    fn primes_cache(&self) -> bool {
        !self.0.demo
    }

    fn read(
        &self,
        scope: Scope,
        key: ReadKey,
        mode: ReadMode,
    ) -> Request<'_, Resource<SchoolResource>> {
        let this = self.clone();
        Box::pin(async move {
            if mode == ReadMode::CacheOnly {
                return this.cached(&scope, &key).await;
            }
            // The UI can cancel a ticket while a request is in flight. Let
            // the exchange finish so the next request can use the session.
            tokio::spawn(async move { this.read_live(scope, key, mode).await })
                .await
                .map_err(|_| ProviderError::TaskFailed)?
        })
    }

    fn reads_detail(&self, _resource: DetailResource) -> bool {
        true
    }

    fn write(&self, scope: Scope, mutation: Mutation) -> Request<'_, WriteOutcome> {
        let this = self.clone();
        Box::pin(async move {
            tokio::spawn(async move { this.submit(scope, mutation).await })
                .await
                .map_err(|_| ProviderError::TaskFailed)?
        })
    }

    fn file(&self, scope: Scope, file: FileRequest) -> Request<'_, OpenFile> {
        let this = self.clone();
        Box::pin(async move {
            tokio::spawn(async move { this.download(scope, file).await })
                .await
                .map_err(|_| ProviderError::TaskFailed)?
        })
    }

    fn startup(&self) -> Request<'_, Startup> {
        Box::pin(async {
            let stores = self.stores().await?;
            blocking(move || {
                let mut startup: Startup =
                    load_json(stores.cache.as_ref(), STARTUP_KEY)?.unwrap_or_default();
                if startup.account.is_none() {
                    if let Some(account) = stores.accounts.selected().map_err(account_error)? {
                        startup.child = account
                            .child_identity
                            .as_ref()
                            .map(|child| child.id().to_string());
                        startup.account = Some(account.id);
                    }
                }
                Ok(startup)
            })
            .await
        })
    }

    fn save_startup(&self, startup: Startup) -> Request<'_, ()> {
        Box::pin(async move {
            let stores = self.stores().await?;
            let this = self.clone();
            let selection = startup
                .account
                .as_ref()
                .zip(startup.child.as_ref())
                .and_then(|(account, child)| {
                    let roster = this.0.roster.read().expect("account roster");
                    let users = this.0.users.read().expect("signed-in users");
                    let user = users.get(account)?;
                    let scope = Scope {
                        account: account.clone(),
                        child: child.clone(),
                    };
                    let identity = roster
                        .get(account)?
                        .account(&scope)?
                        .child_identity
                        .as_ref()?;
                    let chosen = identity.resolve(user).ok()?;
                    let index = user
                        .children
                        .iter()
                        .position(|row| std::ptr::eq(row, chosen))?;
                    Some((user.as_ref().clone(), index))
                });
            blocking(move || {
                let previous: Startup =
                    load_json(stores.cache.as_ref(), STARTUP_KEY)?.unwrap_or_default();
                if let Some(id) = &startup.account {
                    let account = stores.accounts.select(id).map_err(account_error)?;
                    if let Some((user, index)) = selection.filter(|_| {
                        account
                            .child_identity
                            .as_ref()
                            .map(|row| row.id().to_string())
                            != startup.child
                    }) {
                        stores
                            .accounts
                            .select_child(id, &user, index)
                            .map_err(account_error)?;
                    }
                }
                save_json(stores.cache.as_ref(), STARTUP_KEY, &startup)?;
                if !this.0.demo
                    && previous.sync_interval() != startup.sync_interval()
                    && stores.accounts.selected().map_err(account_error)?.is_some()
                {
                    if let Err(error) = this
                        .0
                        .services
                        .schedule_background_sync(startup.sync_interval())
                    {
                        log::warn!("Could not update background sync: {error}");
                    }
                }
                Ok(())
            })
            .await
        })
    }

    fn school_now(&self, scope: Option<&Scope>) -> NaiveDateTime {
        scope
            .and_then(|scope| {
                self.0
                    .clock
                    .read()
                    .expect("school clocks")
                    .get(&scope.account)
                    .map(|clock| clock.at(Instant::now()))
            })
            .unwrap_or_else(|| Local::now().naive_local())
    }

    fn can_connect(&self) -> bool {
        !self.0.demo
    }

    fn can_scan(&self) -> bool {
        cfg!(target_os = "android") && !self.0.demo
    }

    fn can_connect_portal(&self) -> bool {
        // Android is the platform with an in-app browser. The read-only
        // demonstration sign-in never opens a portal.
        self.0.portal && !self.0.demo
    }

    fn can_reply(&self) -> bool {
        // The repository answers a discussion from the reply context of its
        // messages, on the one-shot session that sends a new message.
        ONE_SHOT_AVAILABLE && !self.0.demo
    }

    fn login_spaces(&self, address: String) -> Request<'_, SignInSpaces> {
        Box::pin(self.spaces(address))
    }

    fn connect(&self, credentials: Credentials) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async move {
            self.connect_password(credentials, false)
                .await
                .map(Resource::fresh)
        })
    }

    fn connect_qr(
        &self,
        text: String,
        pin: String,
        remember: bool,
    ) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async move { self.qr(text, pin, remember).await.map(Resource::fresh) })
    }

    fn connect_portal(
        &self,
        address: String,
        parent: bool,
        remember: bool,
    ) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async move {
            self.portal(address, parent, remember)
                .await
                .map(Resource::fresh)
        })
    }

    fn sign_in_time(&self) -> Duration {
        self.0.sign_in_time
    }

    fn portal_time(&self) -> Duration {
        self.0.portal_time
    }
}

#[cfg(test)]
pub(super) mod tests;
