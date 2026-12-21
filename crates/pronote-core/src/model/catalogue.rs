use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use super::{Address, Attachment, Reference, Subject};

/// One topic advertised by the pedagogical forum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForumTopic {
    /// Topic identity.
    pub reference: Reference,
    /// Published topic title.
    pub title: Option<String>,
    /// Display name of the author.
    pub author: Option<String>,
    /// Subject linked to the topic.
    pub subject: Option<Subject>,
    /// Topic themes.
    pub themes: Vec<Reference>,
    /// Moderation mode and publication state from the server.
    pub moderation: Option<String>,
    /// Publication state from the server.
    pub publication_state: Option<String>,
    /// Disconnection hours, without the protocol's placeholder date.
    pub before: Option<NaiveTime>,
    /// End of the disconnection interval.
    pub after: Option<NaiveTime>,
    /// Server role set, kept in its wire notation.
    pub roles: Option<String>,
    /// Number of unread posts.
    pub unread: Option<u32>,
    /// Number of topic members.
    pub members: Option<u32>,
    /// Timestamp used to sort topics.
    pub sorted_at: Option<NaiveDateTime>,
    /// Session-bound action used to open the topic posts.
    #[serde(skip)]
    pub(crate) action: Option<crate::repository::ActionHandle>,
}

/// A post in a pedagogical forum topic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForumPost {
    /// Post identity.
    pub reference: Reference,
    /// Author display name.
    pub author: Option<String>,
    /// Post body.
    pub body: crate::text::RichText,
    /// Date supplied by the server as a display label.
    pub date_label: Option<String>,
    /// Date supplied as a typed value by some instances.
    pub sent_at: Option<NaiveDateTime>,
    /// Whether the post is unread for this account.
    pub unread: bool,
    /// Whether the current account authored the post.
    pub authored: bool,
    /// Whether the post is marked important.
    pub important: bool,
    /// Quoted source author.
    pub source_author: Option<String>,
    /// Quoted source body.
    pub source_body: Option<String>,
    /// Files attached to the post.
    pub attachments: Vec<Attachment>,
}

/// The topic header and its loaded posts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForumConversation {
    /// Topic header returned by the server.
    pub topic: ForumTopic,
    /// Posts in display order.
    pub posts: Vec<ForumPost>,
    /// Whether older posts are available.
    pub before: bool,
    /// Whether newer posts are available.
    pub after: bool,
}

/// A session during which a student can track an internship search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternshipSearchSession {
    /// Session identity and name.
    pub reference: Reference,
    /// Whether this account can edit searches in the session.
    pub can_edit: Option<bool>,
    /// Categories available when entering a search step.
    pub step_kinds: Vec<Reference>,
}

/// A company and the internships it currently advertises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternshipCompany {
    /// Company identity and display name.
    pub reference: Reference,
    /// Commercial name supplied by the company.
    pub trade_name: Option<String>,
    /// Published business address.
    pub address: Address,
    /// Published contact details.
    pub contact: InternshipContact,
    /// Published activity.
    pub activity: Option<Reference>,
    /// Occupations associated with the company.
    pub occupations: Vec<Reference>,
    /// Published company comment.
    pub comment: Option<String>,
    /// Whether the address is the registered head office.
    pub head_office: Option<bool>,
    /// Whether the company entry is published.
    pub published: Option<bool>,
    /// Offers from this company.
    pub offers: Vec<InternshipOffer>,
}

/// Contact details advertised with an internship offer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternshipContact {
    /// Mobile country or dialling prefix and local number.
    pub mobile: Option<(String, String)>,
    /// Landline country or dialling prefix and local number.
    pub phone: Option<(String, String)>,
    /// Fax country or dialling prefix and local number.
    pub fax: Option<(String, String)>,
    /// Contact email address.
    pub email: Option<String>,
    /// Company's published website.
    pub website: Option<String>,
}

/// One internship opportunity and its advertised capacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternshipOffer {
    /// Offer identity.
    pub reference: Reference,
    /// Internship subject.
    pub subject: Option<Reference>,
    /// Detailed subject supplied by the company.
    pub details: Option<String>,
    /// Published offer comment.
    pub comment: Option<String>,
    /// Display label for the duration.
    pub duration: Option<String>,
    /// Duration in days, when the server gives a count.
    pub days: Option<u32>,
    /// Date published with the offer.
    pub date: Option<NaiveDate>,
    /// Number of openings offered.
    pub openings: Option<u32>,
    /// Number of openings filled.
    pub filled: Option<u32>,
    /// Periods named by the offer.
    pub periods: Vec<Reference>,
    /// Website supplied with this offer.
    pub website: Option<String>,
}

/// A selected resource in the kiosk basket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KioskBasketEntry {
    /// Entry identity.
    pub reference: Reference,
    /// Selected resource.
    pub resource: Option<Reference>,
    /// Basket comment.
    pub comment: Option<String>,
    /// Parent of a grouped row.
    pub parent: Option<Reference>,
}

/// Document inbox with source lists retained separately.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentInbox {
    /// Inbox variant echoed by the server.
    pub kind: Option<i64>,
    /// Categories offered by the school.
    pub categories: Vec<DocumentCategory>,
    /// Report cards.
    pub reports: Vec<InboxDocument>,
    /// Competency reports.
    pub competencies: Vec<InboxDocument>,
    /// Diploma, when the school publishes one.
    pub diploma: Option<InboxDocument>,
    /// Documents the school asks the student to provide.
    pub requested: Vec<DocumentRequest>,
    /// School documents.
    pub school: Vec<InboxDocument>,
    /// Documents belonging to the account member.
    pub member: Vec<InboxDocument>,
    /// Documents filed in this inbox.
    pub inbox: Vec<InboxDocument>,
    /// Documents deposited by the student.
    pub deposited: Vec<InboxDocument>,
    /// Documents awaiting an electronic signature.
    pub pending_signatures: Vec<InboxDocument>,
}

/// A colour-coded document category.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentCategory {
    /// Category identifier and label.
    pub reference: Reference,
    /// Server display colour.
    pub colour: Option<String>,
}

/// Readable metadata shared by document inbox rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InboxDocument {
    /// Display title and reference when present.
    pub reference: Reference,
    /// Document consultation kind.
    pub kind: Option<i64>,
    /// Whether the user has yet to read this document.
    pub unread: Option<bool>,
    /// Period for report documents.
    pub period: Option<Reference>,
    /// Class for report documents.
    pub class: Option<Reference>,
    /// Whether a diploma is a certificat de formation générale.
    pub is_cfg: Option<bool>,
    /// Files attached to this document when the instance publishes them.
    pub attachments: Vec<Attachment>,
}

/// One document requested by the school.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentRequest {
    /// Request identity and display label.
    pub reference: Reference,
    /// Type of recipient targeted by the request.
    pub recipient_kind: Option<i64>,
    /// Whether deposit is open on the server date.
    pub deposit_open: Option<bool>,
    /// Whether the document is expected from the current user.
    pub required: Option<bool>,
    /// Whether the submitted document can be opened.
    pub readable: Option<bool>,
    /// Whether the submission can be edited.
    pub editable: Option<bool>,
    /// Documents already attached to this request.
    pub attachments: Vec<Attachment>,
}
