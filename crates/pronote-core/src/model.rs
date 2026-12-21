//! Domain values used by the repository and native UI.

use std::collections::BTreeMap;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::text::RichText;

mod catalogue;
pub use catalogue::*;

/// An element named by the server, with an opaque session-scoped ID.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reference {
    /// Opaque reference for requests on the current session.
    pub id: String,
    /// Field-specific server kind.
    pub kind: Option<i64>,
    /// Display label supplied by the instance.
    pub label: String,
    /// Whether the original reference used a JSON number.
    pub numeric: bool,
    /// Order or position supplied by the instance.
    pub position: Option<i64>,
}

/// A subject or grading service and its display metadata.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subject {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Associated grading service.
    pub service: Option<Reference>,
    /// Order supplied by the server.
    pub order: Option<i64>,
}

/// A teacher and any published contact details.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Teacher {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Email address published to this account.
    pub email: Option<String>,
}

/// A room referenced by a lesson or appointment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    /// Server identity, kind and display label.
    pub reference: Reference,
}

/// A class or teaching group.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Server identity, kind and display label.
    pub reference: Reference,
}

/// A school period selectable in one or more tabs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Period {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Whether the server marks this school period active.
    pub active: Option<bool>,
    /// Server notation kind used by the period.
    pub grading_kind: Option<i64>,
    /// First date of this period, when the instance publishes it.
    pub start: Option<NaiveDate>,
    /// Last date of this period, when the instance publishes it.
    pub end: Option<NaiveDate>,
    /// Date on which the period is scheduled to be published.
    pub publication_date: Option<NaiveDate>,
}

/// Periods available to a student on a given tab.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabPeriods {
    /// Tab that uses this list of periods.
    pub tab: u32,
    /// Periods.
    pub periods: Vec<Period>,
    /// Reference of the period selected by default on this tab.
    pub default_period: Option<Reference>,
}

/// An available page or group of pages.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tab {
    /// Number.
    pub number: u32,
    /// Children.
    pub children: Vec<Tab>,
}

/// A competency framework and its pillars.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Framework {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Pillars.
    pub pillars: Vec<Pillar>,
}

/// Competency frameworks available on a tab.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabFrameworks {
    /// Tab.
    pub tab: u32,
    /// Frameworks.
    pub frameworks: Vec<Framework>,
}

/// A student's current or historical class.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassHistory {
    /// Class.
    pub class: Group,
    /// Current.
    pub current: bool,
    /// With grades.
    pub with_grades: bool,
    /// With programme.
    pub with_programme: bool,
}

/// The logged-in account or a child available in the parent space.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resource {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// School.
    pub school: Option<Reference>,
    /// Class.
    pub class: Option<Group>,
    /// Whether the displayed class is the attachment for this day.
    pub attached_class_today: Option<bool>,
    /// Class history.
    pub class_history: Vec<ClassHistory>,
    /// Teaching groups currently attached to the student.
    pub groups: Vec<Group>,
    /// Photo data when the school includes a string payload.
    pub photo: Option<String>,
    /// Whether the school has a photo for this resource.
    pub has_photo: bool,
    /// Periods.
    pub periods: Vec<TabPeriods>,
    /// Frameworks.
    pub frameworks: Vec<TabFrameworks>,
    /// Useful numbers.
    pub useful_numbers: Vec<Reference>,
    /// Subjects eligible for an exemption declaration.
    pub exemption_subjects: Vec<Subject>,
    /// Whether this student is registered for the brevet.
    pub takes_brevet: Option<bool>,
    /// Classes represented by the parent account.
    pub represented_classes: Vec<Group>,
    /// Whether the parent represents a class.
    pub class_representative: Option<bool>,
    /// Whether the parent is a member of the school board.
    pub board_member: Option<bool>,
    /// Whether this account can communicate with other parents.
    pub parent_discussions: Option<bool>,
    /// Maximum days allowed for an absence declaration.
    pub absence_declaration_limit: Option<i64>,
    /// Maximum days allowed for a short exemption declaration.
    pub short_exemption_limit: Option<i64>,
    /// Maximum days allowed for a long exemption declaration.
    pub long_exemption_limit: Option<i64>,
}

/// A published contact for attendance or bullying concerns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchoolContact {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Role in the school, when published.
    pub role: Option<String>,
    /// Whether messaging is available for this contact.
    pub can_message: bool,
}

/// Contact information and contacts for a school.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Establishment {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Logo.
    pub logo: Option<String>,
    /// Address.
    pub address: Address,
    /// Website.
    pub website: Option<String>,
    /// Postal label.
    pub postal_label: Option<String>,
    /// Has information.
    pub has_information: bool,
    /// Bullying contacts published.
    pub bullying_contacts_published: bool,
    /// Bullying contacts.
    pub bullying_contacts: Vec<SchoolContact>,
    /// School life contacts.
    pub school_life_contacts: Vec<SchoolContact>,
}

/// A postal address as published by the school.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Address {
    /// Nonempty address lines in their original order.
    pub lines: Vec<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// City.
    pub city: Option<String>,
    /// Region.
    pub region: Option<String>,
    /// Country.
    pub country: Option<String>,
}

/// Account resources, school information, and available pages.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    /// Account.
    pub account: Option<Resource>,
    /// Children.
    pub children: Vec<Resource>,
    /// Establishments.
    pub establishments: Vec<Establishment>,
    /// Tabs.
    pub tabs: Vec<Tab>,
    /// Tabs the client omits from navigation.
    pub hidden_tabs: Vec<u32>,
    /// Tabs for which notifications can be shown.
    pub notification_tabs: Vec<u32>,
    /// Absence reasons.
    pub absence_reasons: Vec<Reference>,
    /// Delay reasons.
    pub delay_reasons: Vec<Reference>,
    /// Whether the account can open the school resource kiosk.
    pub kiosk_enabled: bool,
    /// Instance-specific user preferences.
    pub settings: Value,
    /// Flags returned for this login.
    pub session_permissions: Value,
    /// Flags returned for this account.
    pub permissions: Value,
    /// Server rules for access outside school hours.
    pub disconnect_rules: Value,
    /// Instance-specific timetable grid preferences.
    pub timetable_grids: Vec<Value>,
}

/// A published file or link. A reference can require an authenticated download.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attachment {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Link or download URL, when the payload supplies one.
    pub url: Option<String>,
    /// Filename.
    pub filename: Option<String>,
    /// Whether the attachment refers to another item on the instance.
    pub internal: bool,
    /// Session provenance for opening a current file.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// One scheduled lesson with its subjects, teaching staff, and room.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lesson {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Start slot in the timetable grid.
    pub slot: Option<i64>,
    /// Duration in timetable slots.
    pub slot_count: Option<i64>,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Subjects.
    pub subjects: Vec<Subject>,
    /// Teachers.
    pub teachers: Vec<Teacher>,
    /// Rooms.
    pub rooms: Vec<Room>,
    /// Groups.
    pub groups: Vec<Group>,
    /// Other resources.
    pub other_resources: Vec<Reference>,
    /// Status.
    pub status: LessonStatus,
    /// Status label.
    pub status_label: Option<String>,
    /// Whether the server marks this lesson cancelled.
    pub cancelled: bool,
    /// Whether the server marks this lesson changed or moved.
    pub modified: bool,
    /// Whether the lesson takes place online or has a video link.
    pub online: bool,
    /// Links to available video sessions, independent of how attendance is scheduled.
    pub meetings: Vec<VideoMeeting>,
    /// Whether the server identifies the row as replacement teaching.
    pub replacement: bool,
    /// Additional server flags attached to this lesson.
    pub status_flags: BTreeMap<String, bool>,
    /// Linked lesson-log reference used when opening content.
    pub log: Option<Reference>,
    /// Published content categories on the linked log reference.
    pub log_categories: Vec<Reference>,
    /// Whether the timetable advertises published lesson content.
    pub has_content: bool,
    /// Whether the timetable advertises published homework.
    pub has_homework: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) detail_key: Option<String>,
    /// Live request context; never persisted.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// A video link published on a lesson or remote-learning day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoMeeting {
    /// Meeting reference supplied by the timetable.
    pub reference: Reference,
    /// Label of the meeting link.
    pub label: Option<String>,
    /// Destination, when the instance supplies one.
    pub url: Option<String>,
    /// Display comment supplied with the link.
    pub comment: Option<String>,
}

/// Start and end bounds of a school grid slot, in school-local time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SlotBoundary {
    /// Start of this slot.
    pub start: Option<NaiveTime>,
    /// End of this slot.
    pub end: Option<NaiveTime>,
}

/// A scheduled pause at a grid position.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Break {
    /// Display label supplied by the server.
    pub label: String,
    /// Start slot in the timetable grid.
    pub slot: Option<i64>,
}

/// Lessons and display context for a day or school week.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timetable {
    /// Lessons.
    pub lessons: Vec<Lesson>,
    /// Cycle day.
    pub cycle_day: Option<i64>,
    /// Current grid slot in the daily view.
    pub current_slot: Option<i64>,
    /// First slot.
    pub first_slot: Option<i64>,
    /// First lunch slot in the weekly grid.
    pub lunch_start: Option<i64>,
    /// Last lunch slot in the weekly grid.
    pub lunch_end: Option<i64>,
    /// Has cancelled lessons.
    pub has_cancelled_lessons: bool,
    /// Breaks.
    pub breaks: Vec<Break>,
    /// Instance-specific grid preferences.
    pub grid_preferences: Value,
    /// Day and slot markers used in the timetable.
    pub attendance_overlay: Vec<TimetableDay>,
    /// Slot boundaries in grid order when the instance publishes them.
    pub slots: Vec<SlotBoundary>,
}

/// Attendance markers for a day in a timetable week.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimetableDay {
    /// Day index in the timetable cycle.
    pub cycle_day: Option<i64>,
    /// Week index in the school's calendar.
    pub week: Option<i64>,
    /// Lunch attendance marker, when the school supplies it.
    pub lunch: Option<TimetableMarker>,
    /// Additional markers whose shape depends on the timetable settings.
    pub details: Value,
}

/// A label and icon used for a timetable attendance marker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimetableMarker {
    /// Instance icon identifier.
    pub icon: Option<MarkerIcon>,
    /// Explanation supplied by the school.
    pub hint: Option<String>,
}

/// Icon and flags attached to an attendance marker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkerIcon {
    /// Instance icon identifier.
    pub text: Option<String>,
    /// Whether the marker carries the check flag.
    pub check: Option<bool>,
    /// Whether the marker carries the delete flag.
    pub delete: Option<bool>,
}

/// School cycles and day indices on which the selected resource is present.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresenceDomain {
    /// Encoded domain of school cycle numbers.
    pub cycles: Option<String>,
    /// Encoded domain of days present in the timetable.
    pub days: Option<String>,
    /// Message supplied by the server.
    pub message: Option<String>,
}

/// A choice offered by the timetable resource picker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimetableResource {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Has resource.
    pub has_resource: bool,
}

/// A published item in a lesson log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContentEntry {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Description as native text blocks.
    pub description: RichText,
    /// Category.
    pub category: Option<Reference>,
    /// Category icon.
    pub category_icon: Option<String>,
    /// Themes.
    pub themes: Vec<Theme>,
    /// Theme label.
    pub theme_label: Option<String>,
    /// Pathway.
    pub pathway: Option<Reference>,
    /// Files or links associated with the entry.
    pub attachments: Vec<Attachment>,
    /// Quizzes.
    pub quizzes: Vec<Reference>,
}

/// One lesson log and its published entries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LessonContent {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Course.
    pub course: Option<Reference>,
    /// Locked.
    pub locked: bool,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Homework date.
    pub homework_date: Option<NaiveDate>,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Groups.
    pub groups: Vec<Group>,
    /// Teachers.
    pub teachers: Vec<Teacher>,
    /// Entries.
    pub entries: Vec<ContentEntry>,
    /// Curriculum.
    pub curriculum: Vec<Reference>,
}

/// Lesson logs and pedagogical resource selectors.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LessonLog {
    /// Entries.
    pub entries: Vec<LessonContent>,
    /// Resources.
    pub resources: Vec<PedagogicalResource>,
    /// Subjects.
    pub subjects: Vec<Subject>,
    /// Assignments carried by the lesson log response.
    pub homework: Vec<Homework>,
}

/// A resource entry from the lesson-log selector.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PedagogicalResource {
    /// Reference to the actual resource, separate from the selector row.
    pub reference: Reference,
    /// Date attached to the resource.
    pub date: Option<NaiveDateTime>,
    /// Subject attached to the resource.
    pub subject: Option<Subject>,
    /// Themes attached to the resource.
    pub themes: Vec<Theme>,
    /// Whether the resource opens the pedagogical forum.
    pub forum: bool,
}

/// Homework rows and optional controls supplied on the dedicated page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeworkPage {
    /// Assignments due within the requested range.
    pub items: Vec<Homework>,
    /// Optional digital resource selector, with its published wire shape.
    pub digital_resources: Value,
    /// Optional list of supervised tests.
    pub exams: Value,
    /// Optional subject selector.
    pub subjects: Value,
}

/// One assignment and the student's submission and completion state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Homework {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Description as native text blocks.
    pub description: RichText,
    /// Whether the assignment declares formatted text.
    pub formatted: bool,
    /// Date the assignment is due.
    pub due: Option<NaiveDate>,
    /// Date the work was assigned.
    pub assigned: Option<NaiveDate>,
    /// Lesson date associated with the assignment.
    pub lesson_date: Option<NaiveDate>,
    /// Whether the student marked the assignment done.
    pub done: Option<bool>,
    /// Whether the assignment expects work to be submitted.
    pub has_submission: bool,
    /// Whether the student can still submit work.
    pub can_submit: bool,
    /// Server code for the method used to submit work.
    pub submission_kind: Option<i64>,
    /// Whether the assignment is a quiz the student answers in PRONOTE.
    /// The school takes no done state from the student for it.
    pub is_quiz: bool,
    /// Server level used for the estimated difficulty.
    pub difficulty: Option<i64>,
    /// Estimated duration in minutes.
    pub duration: Option<f64>,
    /// Order supplied by the server.
    pub order: Option<i64>,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Text colour.
    pub text_colour: Option<String>,
    /// Label of the group that received the assignment.
    pub audience: Option<String>,
    /// Log.
    pub log: Option<Reference>,
    /// Course.
    pub course: Option<Reference>,
    /// Teachers.
    pub teachers: Vec<Teacher>,
    /// Files or links associated with the entry.
    pub attachments: Vec<Attachment>,
    /// Themes.
    pub themes: Vec<Theme>,
    /// Theme label.
    pub theme_label: Option<String>,
    /// Live request context; never persisted.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// A subject theme used for an assignment or competency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
}

/// A grade with its original spelling and interpreted value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeValue {
    /// Original server value, including any decimal comma or status code.
    pub raw: String,
    /// Interpretation used by clients.
    pub value: GradeMark,
}

/// Display form of a grade: either a stable localisation key for special
/// PRONOTE grade states or a plain value to show as-is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GradeLabel {
    /// Stable localisation key for a special grade state (`|1` to `|8`) or empty mark.
    Key(&'static str),
    /// Plain numeric or literal grade value to display directly.
    Value(String),
}

impl GradeValue {
    /// Maps this grade to a stable localisation key for special states (`|1` to `|8`
    /// and empty) or its trimmed literal value otherwise.
    pub fn label(&self) -> GradeLabel {
        match self.value.label_key() {
            Some(key) => GradeLabel::Key(key),
            None => GradeLabel::Value(self.raw.trim().to_owned()),
        }
    }
}

/// Student and class grades with bounds and scales when published.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Averages {
    /// Student grade on the published scale.
    pub student: Option<GradeValue>,
    /// Average grade for the class.
    pub class: Option<GradeValue>,
    /// Lowest published grade in the class.
    pub minimum: Option<GradeValue>,
    /// Highest published grade in the class.
    pub maximum: Option<GradeValue>,
    /// Scale on which the average is reported.
    pub scale: Option<GradeValue>,
    /// Default grading scale for this period or subject.
    pub default_scale: Option<GradeValue>,
    /// Median grade in the class.
    pub median: Option<GradeValue>,
}

impl Averages {
    /// Returns both overall averages when the school supplies nonempty values for both.
    pub fn student_and_class(&self) -> Option<(&GradeValue, &GradeValue)> {
        let pair = self.student.as_ref().zip(self.class.as_ref())?;
        (pair.0.value != GradeMark::Empty && pair.1.value != GradeMark::Empty).then_some(pair)
    }
}

/// Quiz execution and published options attached to a grade.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradedQuiz {
    /// Reference to this execution.
    pub execution: Reference,
    /// Reference to the associated quiz.
    pub quiz: Option<Reference>,
    /// Whether the quiz is published.
    pub published: Option<bool>,
    /// Whether the execution has finished.
    pub finished: Option<bool>,
    /// Whether the correction is published.
    pub correction_published: Option<bool>,
    /// Server code for the correction release policy.
    pub correction_mode: Option<i64>,
    /// Whether a file is available.
    pub has_file: Option<bool>,
}

/// A graded assignment and its class statistics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Related teaching or grading service.
    pub service: Option<Reference>,
    /// Period.
    pub period: Option<Reference>,
    /// Quiz attempt linked to this mark, if one is published.
    pub quiz: Option<GradedQuiz>,
    /// Date or time supplied by the school.
    pub date: Option<NaiveDate>,
    /// Grade assigned to the student, including special grade states.
    pub mark: Option<GradeValue>,
    /// Scale.
    pub scale: Option<GradeValue>,
    /// Default scale.
    pub default_scale: Option<GradeValue>,
    /// Class average.
    pub class_average: Option<GradeValue>,
    /// Highest published grade for this assignment.
    pub maximum: Option<GradeValue>,
    /// Lowest published grade for this assignment.
    pub minimum: Option<GradeValue>,
    /// Weight in the relevant grading calculation.
    pub coefficient: Option<f64>,
    /// Comment as native text blocks.
    pub comment: RichText,
    /// Themes.
    pub themes: Vec<Theme>,
    /// Whether the grade belongs to a teaching group.
    pub group: bool,
    /// Whether the assignment is optional.
    pub optional: bool,
    /// Whether the assignment is counted as a bonus.
    pub bonus: bool,
    /// Whether the server normalizes this assignment to a scale of 20.
    pub out_of_twenty: bool,
}

/// Published averages for a grading service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubjectAverage {
    /// Subject linked to the record.
    pub subject: Subject,
    /// Averages.
    pub averages: Averages,
    /// Group.
    pub group: bool,
    /// Class supplied with a shared selector row.
    pub class: Option<Group>,
    /// Group supplied with a shared selector row.
    pub group_context: Option<Group>,
    /// Nested services in the shared selector.
    pub services: Vec<SubjectAverage>,
}

/// Assignments, subject averages, and general averages for a period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grades {
    /// Assignments.
    pub assignments: Vec<Grade>,
    /// Subjects.
    pub subjects: Vec<SubjectAverage>,
    /// Overall.
    pub overall: Averages,
    /// Assignment details.
    pub assignment_details: bool,
    /// Subject details.
    pub subject_details: bool,
}

/// Server-supplied explanations of a subject's average calculation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AverageFormula {
    /// Formula.
    pub formula: RichText,
    /// Legend.
    pub legend: RichText,
    /// Accessible formula.
    pub accessible_formula: RichText,
    /// Title.
    pub title: Option<String>,
    /// Window title.
    pub window_title: Option<String>,
}

/// A competency pillar in a framework or report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pillar {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Framework.
    pub framework: Option<Reference>,
    /// Order supplied by the server.
    pub order: Option<i64>,
    /// Framework order.
    pub framework_order: Option<i64>,
    /// Language.
    pub language: bool,
    /// Common core.
    pub common_core: bool,
    /// Related teaching or grading service.
    pub service: Option<Reference>,
    /// Prefixes.
    pub prefixes: Option<String>,
    /// Level.
    pub level: Option<Reference>,
    /// Used.
    pub used: bool,
    /// Editable.
    pub editable: bool,
    /// Score.
    pub score: Option<f64>,
    /// Score hint.
    pub score_hint: RichText,
    /// Instance-specific gauge settings.
    pub jauge: Value,
}

/// One acquired level for a competency evaluation item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EvaluationLevel {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Short label used in the competency grid.
    pub abbreviation: Option<String>,
    /// Order supplied by the server.
    pub order: Option<i64>,
    /// Weight in the relevant grading calculation.
    pub coefficient: Option<f64>,
    /// Pillar.
    pub pillar: Option<Pillar>,
    /// Domain.
    pub domain: Option<Reference>,
    /// Skill assessed for this level.
    pub item: Option<Reference>,
}

/// A competency evaluation spanning one or more skills.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Evaluation {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Teacher.
    pub teacher: Option<Teacher>,
    /// Period.
    pub period: Option<Reference>,
    /// Date or time supplied by the school.
    pub date: Option<NaiveDate>,
    /// Weight in the relevant grading calculation.
    pub coefficient: Option<f64>,
    /// Description as native text blocks.
    pub description: RichText,
    /// Themes.
    pub themes: Vec<Theme>,
    /// Frameworks.
    pub frameworks: Vec<Reference>,
    /// Acquisition levels in display order.
    pub levels: Vec<EvaluationLevel>,
}

/// A teacher or council comment in a report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appreciation {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Title.
    pub title: Option<String>,
    /// Text.
    pub text: RichText,
    /// Closed.
    pub closed: bool,
}

/// Published textual totals in a report card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttendanceSummary {
    /// Absences.
    pub absences: Option<String>,
    /// Delays.
    pub delays: Option<String>,
    /// Punishments.
    pub punishments: Option<String>,
    /// Sanctions.
    pub sanctions: Option<String>,
}

/// One subject, summary, or nested teaching service in a report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportRow {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Teachers.
    pub teachers: Vec<Teacher>,
    /// Averages.
    pub averages: Averages,
    /// Weight in the relevant grading calculation.
    pub coefficient: Option<GradeValue>,
    /// Comments published for the row.
    pub appreciations: Vec<Appreciation>,
    /// Published curriculum items for the subject.
    pub curriculum: Vec<Reference>,
    /// Sub-services displayed under this subject.
    pub children: Vec<ReportRow>,
    /// Attendance summaries published for this row.
    pub absence: AttendanceSummary,
    /// Level.
    pub level: Option<Reference>,
    /// Group.
    pub group: Option<Reference>,
    /// Positioning.
    pub positioning: Option<i64>,
    /// Order of this row group in the report.
    pub group_order: Option<i64>,
    /// Order of this row within its group.
    pub row_order: Option<i64>,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Visibility and layout flags returned with the row.
    pub display_flags: BTreeMap<String, bool>,
    /// Rounding rule as published by the server.
    pub rounding: Value,
}

/// A report card and its published subject rows and general comments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportCard {
    /// Whether the response establishes availability.
    pub availability: ReportAvailability,
    /// Rows.
    pub rows: Vec<ReportRow>,
    /// Summary rows published alongside the individual subjects.
    pub summary_rows: Vec<ReportRow>,
    /// Overall.
    pub overall: Averages,
    /// Attendance summaries for the reporting period.
    pub absence: AttendanceSummary,
    /// Class.
    pub class: Option<Group>,
    /// Student.
    pub student: Option<Reference>,
    /// General comments for the report.
    pub comments: Vec<Appreciation>,
    /// Permission for the general comment list.
    pub comments_editable: Option<bool>,
    /// Comment count.
    pub comment_count: Option<i64>,
    /// Pillars.
    pub pillars: Vec<Pillar>,
    /// Mentions.
    pub mentions: Vec<Reference>,
    /// Print and value metadata on each mention, in list order.
    pub mention_flags: Vec<BTreeMap<String, bool>>,
    /// Commitments.
    pub commitments: Vec<Reference>,
    /// Certifications.
    pub certifications: Vec<Reference>,
    /// Student certifications.
    pub student_certifications: Vec<Reference>,
    /// Placements.
    pub placements: Vec<Reference>,
    /// Orientation.
    pub orientation: Vec<Reference>,
    /// Pathways.
    pub pathways: Vec<Reference>,
    /// Pathway kinds.
    pub pathway_kinds: Vec<Reference>,
    /// Whether each corresponding pathway kind is permitted.
    pub pathway_kind_allowed: Vec<Option<bool>>,
    /// Optional annotation publication data.
    pub annotations: Value,
    /// Optional acknowledgment publication data.
    pub receipts: Value,
    /// Optional report grading scale.
    pub grade_scale: Option<GradeValue>,
    /// Server text describing when the report becomes available.
    pub publication_notice: Option<String>,
    /// Message supplied by the server.
    pub message: Option<String>,
    /// Editable.
    pub editable: bool,
    /// Whether the report includes a subject with grades.
    pub graded_subjects: bool,
    /// Whether the report includes a subject without grades.
    pub ungraded_subjects: bool,
    /// End of cycle score.
    pub end_of_cycle_score: bool,
    /// Positioning.
    pub positioning: Option<i64>,
    /// Graph.
    pub graph: Option<String>,
    /// School-specific report display settings.
    pub display: Value,
}

/// Availability evidence carried by a report response.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportAvailability {
    /// A partial or placeholder report has no publication evidence.
    #[default]
    Unknown,
    /// The report provides a publication notice or an unavailable message.
    Unavailable,
    /// The response contains published grades or comments.
    Published,
}

impl ReportAvailability {
    /// Returns none when the response cannot establish availability.
    pub fn published(self) -> Option<bool> {
        match self {
            Self::Unknown => None,
            Self::Unavailable => Some(false),
            Self::Published => Some(true),
        }
    }
}

/// Count of assessed items at one level in a report row.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompetencyCount {
    /// Level.
    pub level: Reference,
    /// Count.
    pub count: Option<i64>,
}

/// A subject or skill row in a competency report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompetencyRow {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Related teaching or grading service.
    pub service: Option<Reference>,
    /// Service label.
    pub service_label: RichText,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Competency.
    pub competency: Option<Reference>,
    /// Competency label.
    pub competency_label: Option<String>,
    /// Relations.
    pub relations: Vec<Reference>,
    /// Levels.
    pub levels: Vec<CompetencyCount>,
    /// Level hint.
    pub level_hint: RichText,
    /// Position supplied by the server.
    pub position: Option<Reference>,
    /// Position editable.
    pub position_editable: bool,
    /// Appreciation.
    pub appreciation: RichText,
    /// Appreciation editable.
    pub appreciation_editable: bool,
    /// Printable.
    pub printable: bool,
    /// Grouped.
    pub grouped: bool,
}

/// A competency report column and its explanatory text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompetencyColumn {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Hint.
    pub hint: RichText,
}

/// A competency report with its rows, layout, and published comments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompetencyReport {
    /// Columns.
    pub columns: Vec<CompetencyColumn>,
    /// Rows.
    pub rows: Vec<CompetencyRow>,
    /// Report.
    pub report: ReportCard,
    /// School-specific competency report layout.
    pub layout: Value,
    /// Class positioning.
    pub class_positioning: Option<i64>,
    /// Ungraded positioning.
    pub ungraded_positioning: Option<i64>,
    /// Group comments.
    pub group_comments: bool,
}

/// Evaluation rows opened from a competency report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EvaluationDetails {
    /// Title.
    pub title: Option<String>,
    /// Rows.
    pub rows: Vec<CompetencyRow>,
}

/// One attendance or discipline event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchoolEvent {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Field-specific kind supplied by the server.
    pub kind: SchoolEventKind,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Requested at.
    pub requested_at: Option<NaiveDateTime>,
    /// Duration value supplied by the server.
    pub duration: Option<f64>,
    /// Reported duration label, which can exceed one day.
    pub hours: Option<String>,
    /// Number of days reported for the event.
    pub days: Option<f64>,
    /// Whether the event is still open.
    pub open: Option<bool>,
    /// Whether the administration settled the event.
    pub settled: Option<bool>,
    /// Whether the school considers the event justified.
    pub justified: Option<bool>,
    /// Whether the school has yet to confirm an attendance reason.
    pub reason_unknown: bool,
    /// Whether a parent needs to justify the event.
    pub parent_must_justify: bool,
    /// Server state used for attendance justification.
    pub justification_state: Option<i64>,
    /// Justification.
    pub justification: Option<String>,
    /// Reasons.
    pub reasons: Vec<Reference>,
    /// Subject linked to the record.
    pub subject: Option<Subject>,
    /// Exemption.
    pub exemption: Option<String>,
    /// Nature.
    pub nature: Option<Reference>,
    /// Whether the discipline nature asks for acknowledgment.
    pub nature_acknowledgment: Option<bool>,
    /// Decision by.
    pub decision_by: Option<Reference>,
    /// Role of the decision maker.
    pub decision_role: Option<Reference>,
    /// Requested by.
    pub requested_by: Option<Reference>,
    /// Role of the requester.
    pub request_role: Option<Reference>,
    /// Whether the event is linked to a witnessed incident.
    pub incident: bool,
    /// Exclusion.
    pub exclusion: bool,
    /// Comment as native text blocks.
    pub comment: RichText,
    /// Circumstances.
    pub circumstances: RichText,
    /// Documents.
    pub documents: Vec<Attachment>,
    /// Documents submitted for the absence or delay, separate from incident documents.
    pub justification_documents: Vec<Attachment>,
    /// Message supplied for this event only.
    pub message: Option<String>,
    /// Whether this account can edit the event in its current view.
    pub can_edit: Option<bool>,
    /// Whether a parent has acknowledged the event.
    pub parent_acknowledged: Option<bool>,
    /// Server metadata for a ban on entering the school.
    pub access_restriction: Value,
    /// Page.
    pub page: Option<PageTarget>,
}

/// A destination supplied with a home widget or event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageTarget {
    /// Tab.
    pub tab: Option<u32>,
    /// Member.
    pub member: Option<Reference>,
    /// Period.
    pub period: Option<Reference>,
    /// Attendance event discriminator for school-life navigation.
    pub absence: Option<i64>,
    /// Message supplied by the server.
    pub message: Option<String>,
}

/// Attendance totals for a subject.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubjectAttendance {
    /// Subject linked to the record.
    pub subject: Subject,
    /// Group.
    pub group: Option<i64>,
    /// Parent group.
    pub parent_group: Option<i64>,
    /// Parent.
    pub parent: Option<Reference>,
    /// Attended seconds.
    pub attended_seconds: Option<i64>,
    /// Absent seconds.
    pub absent_seconds: Option<i64>,
    /// Excluded lesson seconds.
    pub excluded_lesson_seconds: Option<i64>,
    /// Excluded school seconds.
    pub excluded_school_seconds: Option<i64>,
}

/// An aggregate for one kind of school event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttendanceTotal {
    /// Field-specific kind supplied by the server.
    pub kind: SchoolEventKind,
    /// Total.
    pub total: Option<i64>,
    /// Unjustified.
    pub unjustified: Option<i64>,
    /// Hours.
    pub hours: Option<String>,
}

/// Attendance events, subject statistics, and permissions for a period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attendance {
    /// Events.
    pub events: Vec<SchoolEvent>,
    /// Attendance and exclusion durations per subject.
    pub subjects: Vec<SubjectAttendance>,
    /// Event counts and duration estimates grouped by kind.
    pub totals: Vec<AttendanceTotal>,
    /// Sanctions.
    pub sanctions: Vec<Reference>,
    /// Declaration limit.
    pub declaration_limit: Option<i64>,
    /// Permissions for reporting and editing events.
    pub permissions: Value,
    /// Message supplied by the server.
    pub message: Option<String>,
}

/// A summons issued by the school.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Convocation {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Reason.
    pub reason: Option<Reference>,
    /// Location.
    pub location: Option<Reference>,
    /// Comment as native text blocks.
    pub comment: RichText,
}

/// A category offered in the announcements page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsCategory {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Whether the category is the default selection.
    pub default: bool,
}

/// A school announcement or survey publication.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsItem {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Category.
    pub category: Option<Reference>,
    /// Preview supplied by the list, when available.
    pub preview: RichText,
    /// Author.
    pub author: Option<Reference>,
    /// Publication time in the school's local time.
    pub published_at: Option<NaiveDateTime>,
    /// Expires at.
    pub expires_at: Option<NaiveDateTime>,
    /// Whether the recipient has acknowledged the item.
    pub read: bool,
    /// Server type code for the announcement recipients.
    pub audience_kind: Option<i64>,
    /// Recipient context carried in a read acknowledgment.
    pub audience: Value,
    /// Whether the list identifies the item as a survey.
    pub is_survey: bool,
    /// Details embedded in the response or loaded on demand.
    pub details: Option<NewsDetails>,
    /// Live request context; never persisted.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// Components and audience options loaded for one publication.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsDetails {
    /// Components in their published order.
    pub components: Vec<NewsComponent>,
    /// Optional audience-specific response options.
    pub audience_options: Value,
}

/// A news component with its content and optional answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsComponent {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Title displayed above the body.
    pub title: RichText,
    /// Component body.
    pub body: RichText,
    /// Files or links associated with the component.
    pub attachments: Vec<Attachment>,
    /// Response mode.
    pub response_mode: Option<i64>,
    /// Choices.
    pub choices: Vec<Reference>,
    /// Response value whose shape depends on the question mode.
    pub answer: Value,
    /// Whether this component supports a receipt.
    pub acknowledges: Option<bool>,
}

/// One view of the news page, such as received or sent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsMode {
    /// Field-specific kind supplied by the server.
    pub kind: Option<i64>,
    /// Entries in the order returned by the server.
    pub items: Vec<NewsItem>,
}

/// News items grouped by their list mode and available categories.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    /// Categories.
    pub categories: Vec<NewsCategory>,
    /// Modes.
    pub modes: Vec<NewsMode>,
    /// Messaging disabled.
    pub messaging_disabled: bool,
    /// Variant.
    pub variant: Option<i64>,
}

/// A root or nested row in the messaging list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discussion {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Subject linked to the record.
    pub subject: String,
    /// Is discussion.
    pub is_discussion: bool,
    /// Message count.
    pub message_count: Option<i64>,
    /// Unread count.
    pub unread_count: Option<i64>,
    /// Can reply.
    pub can_reply: bool,
    /// Read.
    pub read: bool,
    /// Closed.
    pub closed: bool,
    /// Can close.
    pub can_close: bool,
    /// Can rename.
    pub can_rename: bool,
    /// Whether the discussion lacks a possession for this account.
    pub non_owned: bool,
    /// Depth of the row in the flattened inbox.
    pub depth: Option<i64>,
    /// Parent row index for a nested discussion.
    pub parent_index: Option<i64>,
    /// Initiator.
    pub initiator: Option<Reference>,
    /// Audience.
    pub audience: Option<String>,
    /// Audience count.
    pub audience_count: Option<i64>,
    /// Date label.
    pub date_label: Option<String>,
    /// Date or time supplied by the school.
    pub date: Option<NaiveDateTime>,
    /// Message possession references carried by the discussion.
    pub possessions: Vec<Reference>,
    /// Reference to the latest message possession.
    pub latest_possession: Option<Reference>,
    /// Participant message.
    pub participant_message: Option<Reference>,
    /// Permission when the server uses the boolean participant field.
    pub participant_permission: Option<bool>,
    /// Window message.
    pub window_message: Option<Reference>,
    /// Labels.
    pub labels: Vec<Reference>,
    /// Live request context; never persisted.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// Discussion rows and labels in the messaging inbox.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discussions {
    /// Rows.
    pub rows: Vec<Discussion>,
    /// Labels.
    pub labels: Vec<Reference>,
    /// Disabled.
    pub disabled: bool,
}

/// A single message in an opened discussion.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Whether this message was sent by the authenticated account.
    pub sent_by_me: Option<bool>,
    /// Message body as native text blocks.
    pub body: RichText,
    /// Sent at.
    pub sent_at: Option<NaiveDateTime>,
    /// Date label formatted by the instance.
    pub date_label: Option<String>,
    /// Explicit HTML rendering flag when supplied.
    pub is_html: Option<bool>,
    /// Source message referenced in a branch.
    pub source: Option<Reference>,
    /// Possession of this message by the current account.
    pub possession: Option<Reference>,
    /// Participant labels shown by the mobile inbox.
    pub participants: [Option<String>; 2],
    /// Hint provided for the participant label on the right.
    pub participant_hint: Option<String>,
    /// Whether this message is an aside in the thread.
    pub is_aside: Option<bool>,
    /// Whether the account lacks its own possession of the message.
    pub non_owned: Option<bool>,
    /// Read.
    pub read: bool,
    /// Files or links associated with the entry.
    pub attachments: Vec<Attachment>,
}

/// Messages and reply actions returned for a selected discussion.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Messages {
    /// Entries in the order returned by the server.
    pub items: Vec<Message>,
    /// Reply actions authorized by the server.
    pub reply_actions: Vec<ReplyAction>,
    /// Total possessions available to the conversation.
    pub possession_count: Option<i64>,
    /// Reply metadata including recipient count.
    pub reply_context: Option<ReplyContext>,
    /// Badge decrement if the request changed read state.
    pub read_count: Option<i64>,
    /// Server message reporting a stale or unavailable discussion.
    pub refresh_error: Option<String>,
}

/// Display metadata about the server's reply target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplyContext {
    /// Reference to the message or discussion being answered.
    pub reference: Reference,
    /// Number of eligible recipients.
    pub recipient_count: Option<i64>,
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// A reply button described by the server, with live request metadata.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplyAction {
    /// Display label and action kind.
    pub reference: Reference,
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// Contents and recipients for a new message or reply.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageDraft {
    /// Subject linked to the record.
    pub subject: String,
    /// Message body as native text blocks.
    pub body: String,
    /// Recipients.
    pub recipients: Vec<Reference>,
    /// Reply to.
    pub reply_to: Option<Reference>,
    /// Reply action.
    pub reply_action: Option<Reference>,
}

/// Whether a messaging preference applies to a weekday.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessagingDay {
    /// Day.
    pub day: Option<i64>,
    /// Enabled.
    pub enabled: bool,
    /// Whether this row represents a holiday instead of a weekday.
    pub holiday: bool,
}

/// Contact limits and automatic reply settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessagingPreferences {
    /// Only parent or student.
    pub only_parent_or_student: Option<bool>,
    /// Before.
    pub before: Option<i64>,
    /// After.
    pub after: Option<i64>,
    /// Working days.
    pub working_days: Vec<MessagingDay>,
    /// Non working days.
    pub non_working_days: Vec<MessagingDay>,
    /// Automatic reply.
    pub automatic_reply: RichText,
}

/// A food label or allergen with its display colour.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuTag {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
}

/// An item served with a meal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Food {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Labels.
    pub labels: Vec<MenuTag>,
    /// Allergens.
    pub allergens: Vec<Reference>,
}

/// Foods served in a course such as a starter or dessert.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DishCategory {
    /// Field-specific kind supplied by the server.
    pub kind: Option<i64>,
    /// Foods.
    pub foods: Vec<Food>,
}

/// One lunch or dinner and its courses.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meal {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Courses.
    pub courses: Vec<DishCategory>,
}

/// Meals served on a date.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuDay {
    /// Date or time supplied by the school.
    pub date: Option<NaiveDate>,
    /// Meals.
    pub meals: Vec<Meal>,
}

/// Published menus for the requested week.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Menus {
    /// Meal days returned for the requested week.
    pub days: Vec<MenuDay>,
    /// Allergens.
    pub allergens: Vec<MenuTag>,
    /// Labels.
    pub labels: Vec<MenuTag>,
    /// Has lunch.
    pub has_lunch: bool,
    /// Has dinner.
    pub has_dinner: bool,
    /// Encoded school cycle domain used by the menu picker.
    pub presence_domain: Option<String>,
}

/// A staff member's subject and teaching hours.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeachingSubject {
    /// Subject linked to the record.
    pub subject: Subject,
    /// Hours.
    pub hours: Option<String>,
}

/// A published staff contact and their teaching assignments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StaffMember {
    /// Teacher.
    pub teacher: Teacher,
    /// Whether this member is the homeroom teacher.
    pub homeroom: Option<bool>,
    /// Role.
    pub role: Option<String>,
    /// Subjects.
    pub subjects: Vec<TeachingSubject>,
}

/// One notification with the server's action and badge count.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notification {
    /// Identifier supplied by the server.
    pub id: String,
    /// Field-specific kind supplied by the server.
    pub kind: Option<i64>,
    /// Action.
    pub action: Option<i64>,
    /// Count.
    pub count: Option<i64>,
    /// Title.
    pub title: RichText,
    /// Message supplied by the server.
    pub message: RichText,
    /// Modalities.
    pub modalities: Option<String>,
}

/// A section containing notifications for a related set of actions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSection {
    /// Identifier supplied by the server.
    pub id: String,
    /// Display label supplied by the server.
    pub label: String,
    /// Notifications listed under this section.
    pub items: Vec<Notification>,
}

/// Notification sections and the total badge count.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationCentre {
    /// Total notification count displayed by the badge.
    pub count: Option<i64>,
    /// Sections.
    pub sections: Vec<NotificationSection>,
}

/// Display metadata for a calendar article.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarExport {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Name.
    pub name: Option<String>,
    /// Timetable.
    pub timetable: Option<bool>,
    /// Agenda.
    pub agenda: Option<bool>,
}

/// Personal information and available calendar exports.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserInformation {
    /// Last name.
    pub last_name: Option<String>,
    /// Given names.
    pub given_names: Option<String>,
    /// Salutation.
    pub salutation: Option<String>,
    /// French national student identifier (INE).
    pub national_student_number: Option<String>,
    /// Address.
    pub address: Address,
    /// Email.
    pub email: Option<String>,
    /// Published telephone number.
    pub phone: Option<String>,
    /// Published international dialling code.
    pub dialling_code: Option<String>,
    /// Active mail.
    pub active_mail: Option<bool>,
    /// Contact and mailing permissions supplied by the school.
    pub permissions: Value,
    /// Per-resource iCalendar export parameters.
    pub calendar_exports: Vec<CalendarExport>,
    /// Whether the server offers a personal calendar link.
    pub personal_link: bool,
    /// Calendar agenda.
    pub calendar_agenda: bool,
    /// Personal events only.
    pub personal_events_only: bool,
    /// Calendar timetable.
    pub calendar_timetable: bool,
}

/// Published account and school permissions for a selected child.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChildInformation {
    /// French national student identifier (INE).
    pub national_student_number: Option<String>,
    /// Child's advertised sign-in name, when supplied.
    pub login: Option<String>,
    /// Whether a credential was advertised. Its value is never retained.
    pub has_password: bool,
    /// Whether the selected child is enrolled for meals.
    pub eats_at_school: Option<bool>,
    /// Whether the family consents to image use.
    pub allows_image: Option<bool>,
    /// Allergies editable.
    pub allergies_editable: bool,
    /// Diet editable.
    pub diet_editable: bool,
    /// Allergies.
    pub allergies: Vec<DietaryItem>,
    /// Dietary restrictions.
    pub dietary_restrictions: Vec<DietaryItem>,
    /// Projects.
    pub projects: Vec<Reference>,
    /// School-supplied medical permissions and contact details.
    pub medical: Value,
    /// School-supplied options and current exit permission.
    pub exit_permission: Value,
}

/// An allergy or dietary restriction listed by the school.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DietaryItem {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Active.
    pub active: bool,
    /// Food.
    pub food: Option<bool>,
}

/// Identity and school details from the shared student record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudentRecord {
    /// Identity.
    pub identity: Option<Reference>,
    /// School record fields supplied when access is granted.
    pub schooling: Value,
    /// Guardians.
    pub guardians: Vec<Reference>,
    /// Project types.
    pub project_types: Vec<Reference>,
    /// Project reasons.
    pub project_reasons: Vec<Reference>,
    /// Certifications.
    pub certifications: Vec<Reference>,
    /// Memos.
    pub memos: Vec<Reference>,
}

/// A scheduled agenda event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgendaItem {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Publication time in the school's local time.
    pub published_at: Option<NaiveDateTime>,
    /// Comment as native text blocks.
    pub comment: RichText,
    /// Display colour supplied by the server.
    pub colour: Option<String>,
    /// Class council.
    pub class_council: bool,
    /// Recurring.
    pub recurring: bool,
    /// All day.
    pub all_day: bool,
    /// Files or links associated with the entry.
    pub attachments: Vec<Attachment>,
    /// Students.
    pub students: Vec<Reference>,
}

/// Events and calendar metadata for the agenda.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Agenda {
    /// Entries in the order returned by the server.
    pub items: Vec<AgendaItem>,
    /// Categories.
    pub categories: Vec<MenuTag>,
    /// Days in month.
    pub days_in_month: Vec<Reference>,
    /// Forecast start.
    pub forecast_start: Option<NaiveDate>,
    /// Forecast end.
    pub forecast_end: Option<NaiveDate>,
    /// Calendar export.
    pub calendar_export: Option<bool>,
    /// Server options for calendar export.
    pub calendar_options: Value,
    /// Classes and groups offered in the event selector.
    pub classes: Vec<Group>,
}

/// A school appointment available in the appointment page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appointment {
    /// Server identity, kind and display label.
    pub reference: Reference,
    /// Start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// End in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Location.
    pub location: Option<Room>,
    /// Participants.
    pub participants: Vec<Reference>,
    /// Comment as native text blocks.
    pub comment: RichText,
}

/// School appointments, locations and contact information.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appointments {
    /// Entries in the order returned by the server.
    pub items: Vec<Appointment>,
    /// Locations.
    pub locations: Vec<Room>,
    /// Published telephone number.
    pub phone: Option<String>,
    /// Published international dialling code.
    pub dialling_code: Option<String>,
}

/// A link posted on the home page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsefulLink {
    /// Display label supplied by the server.
    pub label: String,
    /// Url.
    pub url: Option<String>,
    /// Comment as native text blocks.
    pub comment: RichText,
}

/// Attendance and remote learning planned for a school day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteDay {
    /// Date or time supplied by the school.
    pub date: Option<NaiveDate>,
    /// On site.
    pub on_site: bool,
    /// Remote.
    pub remote: bool,
    /// All day.
    pub all_day: bool,
    /// Lessons.
    pub lessons: Option<String>,
    /// Work slots.
    pub work_slots: Option<String>,
    /// Meetings.
    pub meetings: Vec<VideoMeeting>,
}

/// A supervised exam listed on the home page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exam {
    /// Reference and title supplied by the school.
    pub reference: Reference,
    /// Subject tested by this exam.
    pub subject: Option<Subject>,
    /// Exam start in the school's local time.
    pub starts_at: Option<NaiveDateTime>,
    /// Exam end in the school's local time.
    pub ends_at: Option<NaiveDateTime>,
    /// Display colour supplied by the school.
    pub colour: Option<String>,
    /// Rooms hosting the exam.
    pub rooms: Vec<Room>,
}

/// The combined home page for a student or selected child.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    /// Date or time supplied by the school.
    pub date: Option<NaiveDate>,
    /// Date explicitly selected when loading the dashboard.
    pub requested_date: Option<NaiveDate>,
    /// Next date.
    pub next_date: Option<NaiveDate>,
    /// State of each known widget by its wire key.
    pub widgets: BTreeMap<String, WidgetPresence>,
    /// Local child identity of the requested dashboard when in parent space.
    pub child: Option<String>,
    /// Timetable preview for the selected date.
    pub timetable: Timetable,
    /// Homework.
    pub homework: Vec<Homework>,
    /// Grades.
    pub grades: Grades,
    /// Grade page.
    pub grade_page: Option<PageTarget>,
    /// Evaluations.
    pub evaluations: Vec<Evaluation>,
    /// Evaluation page.
    pub evaluation_page: Option<PageTarget>,
    /// Attendance.
    pub attendance: Vec<SchoolEvent>,
    /// Attendance label.
    pub attendance_label: Option<String>,
    /// Agenda.
    pub agenda: Vec<AgendaItem>,
    /// News.
    pub news: Vec<NewsItem>,
    /// Discussions.
    pub discussions: Vec<Discussion>,
    /// Menus.
    pub menus: Vec<MenuDay>,
    /// Class council.
    pub class_council: Option<AgendaItem>,
    /// Exams.
    pub exams: Vec<Exam>,
    /// Number of documents that still require a signature.
    pub documents_to_sign: Option<i64>,
    /// Remote learning.
    pub remote_learning: bool,
    /// Remote and on-site attendance markers for upcoming days.
    pub remote_days: Vec<RemoteDay>,
    /// Useful links title.
    pub useful_links_title: Option<String>,
    /// Useful links.
    pub useful_links: Vec<UsefulLink>,
    /// Kiosk enabled.
    pub kiosk_enabled: bool,
    /// Kiosk resources.
    pub kiosk_resources: Vec<KioskResource>,
    /// Elections.
    pub elections: Vec<Reference>,
    /// Quizzes.
    pub quizzes: Vec<Reference>,
    /// Memo.
    pub memo: RichText,
    /// Whether the account is in a scheduled period of restricted access.
    pub outside_connection_hours: bool,
    /// Server rules for access outside school hours.
    pub disconnect_rules: Value,
    /// Partner and election widgets whose fields vary by school.
    pub other_widgets: BTreeMap<String, Value>,
}

/// Whether the server included a usable widget, an empty object, or no widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetPresence {
    /// The response omitted the widget.
    Absent,
    /// The response included an empty widget object.
    Placeholder,
    /// The widget payload was supplied, possibly with an empty list.
    Supplied,
}

/// A resource advertised by the school textbook or home kiosk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KioskResource {
    /// Resource reference.
    pub reference: Reference,
    /// Display title.
    pub title: Option<String>,
    /// Publisher name.
    pub publisher: Option<String>,
    /// Published description.
    pub description: RichText,
    /// Whether the resource publishes a link action.
    pub has_link: Option<bool>,
    /// Actions offered for the resource.
    pub supported_actions: Option<String>,
    /// External launch link, when the publisher supplies one.
    pub link: Option<String>,
}

/// Main display status of a lesson. Flags on the lesson preserve overlaps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum LessonStatus {
    /// The lesson is scheduled as usual.
    #[default]
    Normal,
    /// The lesson will not take place.
    Cancelled,
    /// The school changed the schedule or details.
    Modified,
    /// The lesson takes place online.
    Online,
    /// The server supplied an informational label for a non-cancelled lesson.
    Notice(String),
}

/// An interpreted numeric grade or a special grade state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum GradeMark {
    /// Numeric grade on the associated scale.
    Number(f64),
    /// The student was absent.
    Absent,
    /// The student was exempt.
    Exempt,
    /// The work was not graded.
    NotGraded,
    /// The student was unfit to take part.
    Unfit,
    /// The work was not returned.
    NotReturned,
    /// Absence counted as zero.
    AbsentZero,
    /// Missing work counted as zero.
    NotReturnedZero,
    /// The school awarded congratulations.
    Congratulations,
    /// The server supplied a code this client does not interpret.
    Code(i64),
    /// Empty grade value.
    #[default]
    Empty,
    /// Other text used in place of a grade.
    Other,
}

impl GradeMark {
    /// Returns the stable localisation key for a special grade state (`|1` to `|8`)
    /// or an empty mark, and `None` for numeric marks, unknown codes, or other text.
    pub fn label_key(&self) -> Option<&'static str> {
        match self {
            Self::Absent => Some("grade-absent"),
            Self::Exempt => Some("grade-excused"),
            Self::NotGraded => Some("grade-ungraded"),
            Self::Unfit => Some("grade-unfit"),
            Self::NotReturned => Some("grade-not-returned"),
            Self::AbsentZero => Some("grade-absent-zero"),
            Self::NotReturnedZero => Some("grade-not-returned-zero"),
            Self::Congratulations => Some("grade-congratulations"),
            Self::Empty => Some("grade-missing"),
            Self::Number(_) | Self::Code(_) | Self::Other => None,
        }
    }
}

/// Attendance and discipline kinds reported by the school.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SchoolEventKind {
    /// Absence from school or class.
    Absence,
    /// Late arrival.
    Delay,
    /// Exemption from participation.
    Exemption,
    /// Removal from school or class.
    Exclusion,
    /// A punishment issued by the school.
    Punishment,
    /// A formal sanction.
    Sanction,
    /// A protective measure.
    ProtectiveMeasure,
    /// An instance-specific event kind.
    Other(i64),
    /// The server omitted the kind.
    #[default]
    Unspecified,
}
