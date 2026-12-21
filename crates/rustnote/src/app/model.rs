//! School records consumed by the UI. Dates are local to the establishment.

use std::collections::HashSet;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use super::provider::WriteKind;

/// A student or parent account and the children it can display.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientInfo {
    pub id: String,
    pub name: String,
    pub establishment: String,
    pub login: Option<String>,
    pub parent: bool,
    pub children: Vec<Student>,
}

/// Identity and calendar feed for a student.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Student {
    pub id: String,
    pub name: String,
    pub class_name: String,
    pub birthday: Option<NaiveDate>,
    pub email: String,
    pub address: String,
    pub ical_url: String,
    #[serde(default)]
    pub access: Capabilities,
}

/// Contact information published for the student account.
#[derive(Clone, Debug, Default)]
pub struct Identity {
    pub email: String,
    pub address: String,
}

/// Tabs and actions enabled for this particular account and student.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Capabilities {
    pub tabs: HashSet<String>,
    pub writes: HashSet<WriteKind>,
    pub files: bool,
}

/// A taught subject and its timetable colour.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Subject {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub color: u32,
}

/// A file or link provided by the establishment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub url: String,
    /// Stable authenticated file ID, when the attachment is not an external link.
    #[serde(default)]
    pub reference: Option<String>,
}

/// A timetable entry and its lesson content.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub subject: Subject,
    pub starts: NaiveDateTime,
    pub ends: Option<NaiveDateTime>,
    #[serde(default)]
    pub place: Option<usize>,
    #[serde(default)]
    pub duration_slots: Option<usize>,
    pub teacher: String,
    pub room: String,
    pub group: String,
    pub status: LessonStatus,
    pub status_label: Option<String>,
    pub content: String,
    pub attachments: Vec<Attachment>,
}

/// Lesson-log content fetched separately from a timetable row.
#[derive(Clone, Debug)]
pub struct LessonContent {
    pub lesson_id: String,
    pub content: String,
    pub attachments: Vec<Attachment>,
}

/// A dated event visible in the school agenda.
#[derive(Clone, Debug)]
pub struct AgendaEvent {
    pub id: String,
    pub starts: NaiveDateTime,
    pub ends: Option<NaiveDateTime>,
    pub title: String,
    pub location: String,
    pub body: String,
}

/// A dated lesson-log entry that may exist independently of a timetable row.
#[derive(Clone, Debug)]
pub struct LessonLogEntry {
    pub id: String,
    pub date: NaiveDate,
    pub subject: String,
    pub title: String,
    pub body: String,
    pub forum: bool,
    pub attachments: Vec<Attachment>,
}

/// A link or contact note published on the school dashboard.
#[derive(Clone, Debug)]
pub struct SchoolLink {
    pub label: String,
    pub url: String,
    pub comment: String,
}

/// A published document with a durable record ID and zero or more files or links.
#[derive(Clone, Debug)]
pub struct SchoolDocument {
    pub id: String,
    pub published: Option<NaiveDate>,
    pub title: String,
    pub body: String,
    pub unread: bool,
    pub attachments: Vec<Attachment>,
    pub attachment: Attachment,
}

/// Clock boundaries for one school slot. Breaks can separate adjacent slots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GridSlot {
    pub start: NaiveTime,
    pub end: NaiveTime,
}

/// Ordered slot boundaries and the raw lessons for the requested date range.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Timetable {
    pub slots: Vec<GridSlot>,
    pub lessons: Vec<Lesson>,
}

/// The timetable state reported by the establishment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LessonStatus {
    Scheduled,
    Cancelled,
    Modified,
}

/// Assigned work and the student's completion state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Homework {
    pub id: String,
    pub subject: Subject,
    pub due: NaiveDate,
    pub title: String,
    pub description: String,
    pub done: bool,
    /// The school takes the done state from the student for this assignment.
    /// False where the work is handed in online, as in the official client.
    pub manual_switch: bool,
    pub attachments: Vec<Attachment>,
}

/// A term or other grading interval.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Period {
    pub id: String,
    pub starts: Option<NaiveDate>,
    pub ends: Option<NaiveDate>,
    pub name_key: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub current: bool,
}

/// The published average and any class statistics on their reported scale.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Average {
    pub student: Option<f32>,
    pub class: Option<f32>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub change: Option<f32>,
    pub scale: Option<f32>,
}

/// An individual mark on its original scale.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grade {
    pub id: String,
    pub date: Option<NaiveDate>,
    pub title: String,
    pub mark: GradeMark,
    pub out_of: Option<f32>,
    pub class_average: Option<f32>,
    #[serde(default)]
    pub minimum: Option<f32>,
    #[serde(default)]
    pub maximum: Option<f32>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub bonus: bool,
    pub coefficient: Option<f32>,
    pub comment: String,
}

/// Numeric and special marks must survive projection without inventing a zero.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GradeMark {
    Score(f32),
    Missing,
    Absent,
    AbsentZero,
    Excused,
    Unfit,
    NotReturned,
    NotReturnedZero,
    Congratulations,
    Ungraded,
}

/// Marks and average for one subject in one term.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubjectGrades {
    pub subject: Subject,
    pub average: Average,
    pub coefficient: Option<f32>,
    pub grades: Vec<Grade>,
}

/// All marks for a term.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grades {
    pub period_id: String,
    pub average: Average,
    pub subjects: Vec<SubjectGrades>,
}

/// A school evaluation and the level achieved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evaluation {
    pub id: String,
    pub period_id: String,
    pub subject: Subject,
    pub title: String,
    pub date: NaiveDate,
    pub teacher: String,
    pub description: String,
    pub level: Option<Level>,
}

/// The four skill levels shown to students and parents.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Level {
    Insufficient,
    Developing,
    Satisfactory,
    Advanced,
}

impl Level {
    /// Returns the index into the UI's level scale.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A teacher's report entry for one subject.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReportSubject {
    pub subject: Subject,
    pub teacher: String,
    pub average: Average,
    pub absent_hours: Option<u32>,
    pub comment: String,
}

/// Publication state and grades for a school report.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub period_id: String,
    pub published: bool,
    pub published_on: Option<NaiveDate>,
    pub subjects: Vec<ReportSubject>,
    pub comment: String,
    pub document: Option<Attachment>,
}

/// An absence reported by school staff.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Absence {
    pub id: String,
    pub starts: NaiveDateTime,
    pub ends: NaiveDateTime,
    pub reason: String,
    pub justified: bool,
}

/// A late arrival recorded by the school.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Delay {
    pub id: String,
    pub at: NaiveDateTime,
    pub minutes: u32,
    pub reason: String,
    pub justified: bool,
}

/// An assigned detention or other disciplinary action.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Punishment {
    pub id: String,
    pub at: NaiveDateTime,
    pub name: String,
    pub reason: String,
    pub given_by: String,
    pub duration_minutes: u32,
    pub assignment: String,
}

/// School attendance and discipline records.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Attendance {
    pub absences: Vec<Absence>,
    pub delays: Vec<Delay>,
    pub punishments: Vec<Punishment>,
}

/// A message within a discussion.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub author: String,
    pub sent_at: Option<NaiveDateTime>,
    pub date_label: String,
    pub body: String,
    pub outgoing: bool,
    pub attachments: Vec<Attachment>,
}

/// A discussion listed in the student's inbox.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Discussion {
    pub id: String,
    pub subject: String,
    pub correspondent: String,
    pub unread: u32,
    pub closed: bool,
    pub messages: Vec<Message>,
}

/// A school announcement with an optional survey.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Information {
    pub id: String,
    pub title: String,
    pub author: String,
    pub published: NaiveDate,
    pub category_key: String,
    pub read: bool,
    pub summary: String,
    pub paragraphs: Vec<String>,
    pub attachments: Vec<Attachment>,
    /// The school acknowledges a survey by its answer, never by opening it,
    /// whether the interface has a form for it or not.
    pub is_survey: bool,
    pub survey: Option<Survey>,
}

/// A single-choice survey.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Survey {
    pub question: String,
    pub options: Vec<String>,
    pub response: Option<usize>,
}

/// Lunch dishes organised by course.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Menu {
    pub date: NaiveDate,
    pub starter: String,
    pub main: String,
    pub side: String,
    pub dessert: String,
    pub vegetarian: bool,
}

/// A teacher, the subjects taught and the ability to receive messages.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeachingStaff {
    pub id: String,
    pub name: String,
    pub subjects: Vec<Subject>,
    pub can_message: bool,
    pub head_teacher: bool,
}

/// An establishment returned by account setup search.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Establishment {
    pub name: String,
    pub town: String,
    pub distance_km: f32,
    pub url: String,
}

/// Account setup credentials held for the duration of a connection attempt.
#[derive(Default)]
pub struct Credentials {
    pub address: String,
    pub username: String,
    pub password: String,
    pub parent: bool,
    pub remember: bool,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("parent", &self.parent)
            .field("remember", &self.remember)
            .finish_non_exhaustive()
    }
}

/// All school data displayed by the application.
#[derive(Clone, Debug, Default)]
pub struct SchoolData {
    pub home_date: Option<NaiveDate>,
    pub outside_connection_hours: bool,
    pub documents_to_sign: usize,
    pub school_links: Vec<SchoolLink>,
    pub home_menus: Vec<Menu>,
    pub home_grades: Option<Grades>,
    pub identity: Identity,
    pub timetable: Timetable,
    pub homework: Vec<Homework>,
    pub grade_periods: Vec<Period>,
    pub skill_periods: Vec<Period>,
    pub report_periods: Vec<Period>,
    pub grades: Vec<Grades>,
    pub evaluations: Vec<Evaluation>,
    pub reports: Vec<Report>,
    pub attendance: Attendance,
    pub discussions: Vec<Discussion>,
    pub information: Vec<Information>,
    pub menus: Vec<Menu>,
    pub teachers: Vec<TeachingStaff>,
    pub agenda: Vec<AgendaEvent>,
    pub lesson_log: Vec<LessonLogEntry>,
    pub contents_resources: Vec<LessonLogEntry>,
    pub documents: Vec<SchoolDocument>,
    pub digital_textbooks: Vec<SchoolDocument>,
    pub pedagogical_forums: Vec<SchoolDocument>,
}
