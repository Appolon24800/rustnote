//! Object-safe asynchronous data boundary for the UI.

use std::{future::Future, pin::Pin};

use chrono::NaiveDateTime;

use super::model::*;

/// The age of a resource as reported by its provider.
#[derive(Clone, Copy, Debug)]
pub enum Freshness {
    Fresh,
    Stale { fetched_at: NaiveDateTime },
}

/// A resource and the freshness of the version being displayed.
#[derive(Debug)]
pub struct Resource<T> {
    pub data: T,
    pub freshness: Freshness,
}

/// Failure classes that the UI can report or retry.
#[derive(Clone, Copy, Debug)]
pub enum ProviderError {
    Offline,
    WrongCredentials,
    Suspended,
    Unavailable,
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Offline => "network unavailable",
            Self::WrongCredentials => "credentials rejected",
            Self::Suspended => "establishment suspended",
            Self::Unavailable => "resource unavailable",
        })
    }
}

impl std::error::Error for ProviderError {}

/// A provider operation that can run on the background runtime.
pub type Request<'a, T> =
    Pin<Box<dyn Future<Output = Result<Resource<T>, ProviderError>> + Send + 'a>>;

/// Reads the resources used by each destination and connects new accounts.
pub trait DataProvider: Send + Sync {
    /// Returns accounts and their student identities.
    fn accounts(&self) -> Request<'_, Vec<ClientInfo>>;
    /// Returns scheduled lessons and their content.
    fn timetable(&self) -> Request<'_, Vec<Lesson>>;
    /// Returns assignments and their completion state.
    fn homework(&self) -> Request<'_, Vec<Homework>>;
    /// Returns the grading intervals available to the account.
    fn periods(&self) -> Request<'_, Vec<Period>>;
    /// Returns marks and class statistics by period.
    fn grades(&self) -> Request<'_, Vec<Grades>>;
    /// Returns evaluations and the levels achieved.
    fn evaluations(&self) -> Request<'_, Vec<Evaluation>>;
    /// Returns reports, including publication status.
    fn reports(&self) -> Request<'_, Vec<Report>>;
    /// Returns absence records.
    fn absences(&self) -> Request<'_, Vec<Absence>>;
    /// Returns late arrivals.
    fn delays(&self) -> Request<'_, Vec<Delay>>;
    /// Returns disciplinary records.
    fn punishments(&self) -> Request<'_, Vec<Punishment>>;
    /// Returns discussions and their messages.
    fn discussions(&self) -> Request<'_, Vec<Discussion>>;
    /// Returns announcements and surveys.
    fn information(&self) -> Request<'_, Vec<Information>>;
    /// Returns the lunch menus available to the student.
    fn menus(&self) -> Request<'_, Vec<Menu>>;
    /// Returns the people teaching the student's classes.
    fn teachers(&self) -> Request<'_, Vec<TeachingStaff>>;
    /// Returns establishments ordered by distance.
    fn establishments(&self) -> Request<'_, Vec<Establishment>>;
    /// Checks credentials and returns the account.
    fn connect(&self, credentials: Credentials) -> Request<'_, ClientInfo>;
}

impl SchoolData {
    /// Reads independent resources concurrently and keeps the oldest stale timestamp.
    pub async fn load(provider: &dyn DataProvider) -> Result<Resource<Self>, ProviderError> {
        let (
            accounts,
            timetable,
            homework,
            periods,
            grades,
            evaluations,
            reports,
            absences,
            delays,
            punishments,
            discussions,
            information,
            menus,
            teachers,
        ) = tokio::try_join!(
            provider.accounts(),
            provider.timetable(),
            provider.homework(),
            provider.periods(),
            provider.grades(),
            provider.evaluations(),
            provider.reports(),
            provider.absences(),
            provider.delays(),
            provider.punishments(),
            provider.discussions(),
            provider.information(),
            provider.menus(),
            provider.teachers(),
        )?;
        let freshness = [
            accounts.freshness,
            timetable.freshness,
            homework.freshness,
            periods.freshness,
            grades.freshness,
            evaluations.freshness,
            reports.freshness,
            absences.freshness,
            delays.freshness,
            punishments.freshness,
            discussions.freshness,
            information.freshness,
            menus.freshness,
            teachers.freshness,
        ]
        .into_iter()
        .filter_map(|value| match value {
            Freshness::Fresh => None,
            Freshness::Stale { fetched_at } => Some(fetched_at),
        })
        .min()
        .map_or(Freshness::Fresh, |fetched_at| Freshness::Stale {
            fetched_at,
        });
        Ok(Resource {
            freshness,
            data: Self {
                accounts: accounts.data,
                timetable: timetable.data,
                homework: homework.data,
                periods: periods.data,
                grades: grades.data,
                evaluations: evaluations.data,
                reports: reports.data,
                attendance: Attendance {
                    absences: absences.data,
                    delays: delays.data,
                    punishments: punishments.data,
                },
                discussions: discussions.data,
                information: information.data,
                menus: menus.data,
                teachers: teachers.data,
            },
        })
    }
}
