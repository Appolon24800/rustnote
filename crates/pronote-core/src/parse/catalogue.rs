use super::*;

/// Reads topics in the `fpcr_Sujets` forum response.
pub fn forum_topics(v: &Value) -> Vec<ForumTopic> {
    rows(&v["listeSujets"], |v| ForumTopic {
        reference: reference(v),
        title: string(&v["titre"]),
        author: string(&v["strAuteur"]),
        subject: optional(&v["matiere"], subject),
        themes: refs(&v["listeThemes"]),
        moderation: string(&v["genreModeration"]),
        publication_state: string(&v["etatPub"]),
        before: datetime(&v["heureAvant"]).map(|value| value.time()),
        after: datetime(&v["heureApres"]).map(|value| value.time()),
        roles: string(&v["roles"]),
        unread: unsigned(&v["nbNonLu"]),
        members: unsigned(&v["nbMembres"]),
        sorted_at: datetime(&v["dateTri"]),
        action: Some(crate::repository::ActionHandle::unbound(v)),
    })
}

/// Reads the posts returned by an `fpcr_Posts` request.
pub fn forum_conversation(v: &Value, topic: ForumTopic) -> ForumConversation {
    ForumConversation {
        topic,
        posts: rows(&v["listePosts"], |v| ForumPost {
            reference: reference(v),
            author: string(&v["strAuteur"]),
            body: rich(&v["contenu"]),
            date_label: string(&v["strDate"]),
            sent_at: datetime(choose(v, &["date", "datePost"])),
            unread: boolean(&v["nonLu"]).unwrap_or_default(),
            authored: boolean(&v["estAuteur"]).unwrap_or_default(),
            important: boolean(&v["estImportant"]).unwrap_or_default(),
            source_author: string(&v["strAuteurSource"]),
            source_body: string(&v["contenuSource"]),
            attachments: rows(
                choose(
                    v,
                    &["listeDocumentsJoints", "listePiecesJointes", "listePJ"],
                ),
                attachment,
            ),
        }),
        before: boolean(&v["before"]).unwrap_or_default(),
        after: boolean(&v["after"]).unwrap_or_default(),
    }
}

/// Reads the available internship search sessions.
pub fn internship_search_sessions(v: &Value) -> Vec<InternshipSearchSession> {
    rows(&v["listeSessionsStages"], |v| InternshipSearchSession {
        reference: reference(v),
        can_edit: boolean(&v["avecSaisie"]),
        step_kinds: refs(&v["listeNaturesDemarche"]),
    })
}

/// Reads companies and their nested internship offers.
pub fn internship_companies(v: &Value) -> Vec<InternshipCompany> {
    rows(&v["listeEntreprises"], |v| InternshipCompany {
        reference: reference(v),
        trade_name: nonempty(&v["nomCommercial"]),
        address: Address {
            lines: ["adresse1", "adresse2", "adresse3", "adresse4"]
                .into_iter()
                .filter_map(|key| nonempty(&v[key]))
                .collect(),
            postal_code: nonempty(&v["codePostal"]),
            city: nonempty(&v["ville"]),
            ..Address::default()
        },
        contact: InternshipContact {
            mobile: phone(v, "indMobile", "numeroMobile"),
            phone: phone(v, "indFixe", "numeroFixe"),
            fax: phone(v, "indFax", "numeroFax"),
            email: nonempty(&v["email"]),
            website: nonempty(&v["siteInternet"]),
        },
        activity: optional(&v["activite"], reference),
        occupations: refs(&v["listeMetiers"]),
        comment: nonempty(&v["commentairePublie"]),
        head_office: boolean(&v["estSiegeSocial"]),
        published: boolean(&v["estPublie"]),
        offers: rows(&v["listeOffresStages"], internship_offer),
    })
}

fn internship_offer(v: &Value) -> InternshipOffer {
    InternshipOffer {
        reference: reference(v),
        subject: optional(&v["sujet"], reference),
        details: nonempty(&v["sujetDetaille"]),
        comment: nonempty(&v["commentaire"]),
        duration: nonempty(&v["duree"]),
        days: unsigned(&v["dureeEnJours"]),
        date: date(&v["date"]),
        openings: unsigned(&v["nbPropose"]),
        filled: unsigned(&v["nbPourvus"]),
        periods: refs(&v["periodes"]),
        website: nonempty(&v["siteWeb"]),
    }
}

fn phone(v: &Value, prefix: &str, number: &str) -> Option<(String, String)> {
    Some((
        string(&v[prefix]).unwrap_or_default(),
        nonempty(&v[number])?,
    ))
}

fn nonempty(v: &Value) -> Option<String> {
    string(v).filter(|value| !value.is_empty())
}

/// Reads the textbook catalogue from `ManuelsNumeriques`.
pub fn digital_textbooks(v: &Value) -> Vec<KioskResource> {
    kiosk(v)
}

/// Reads the kiosk basket when published. An empty object does not contain a basket.
pub fn kiosk_basket(v: &Value) -> Option<Vec<KioskBasketEntry>> {
    let list = &v["listeRessourceKiosque"];
    typed(list).as_array()?;
    Some(rows(list, |v| KioskBasketEntry {
        reference: reference(v),
        resource: optional(&v["ressource"], reference),
        comment: string(&v["commentaire"]),
        parent: optional(&v["pere"], reference),
    }))
}

/// Reads granular textbook selection references when that list is published.
pub fn granular_textbook_resources(v: &Value) -> Option<Vec<Reference>> {
    let list = &v["listeRessources"];
    typed(list).as_array()?;
    Some(refs(list))
}

/// Reads report, diploma and file metadata from the document inbox.
pub fn document_inbox(v: &Value) -> DocumentInbox {
    DocumentInbox {
        kind: integer(&v["genreRequeteCasier"]),
        categories: rows(&v["categories"], |v| DocumentCategory {
            reference: reference(v),
            colour: string(&v["couleur"]),
        }),
        reports: rows(&v["listeBulletins"], inbox_document),
        competencies: rows(&v["listeBilansPeriodiques"], inbox_document),
        diploma: optional(&v["diplome"], inbox_document),
        requested: rows(&v["listeNaturesDocumentsAFournir"], |v| DocumentRequest {
            reference: reference(v),
            recipient_kind: integer(&v["genreDestinataireCollecte"]),
            deposit_open: boolean(&v["docDeposableALaDate"]),
            required: boolean(&v["estDocADeposer"]),
            readable: boolean(&v["docConsultable"]),
            editable: boolean(&v["docEditable"]),
            attachments: rows(&v["listePJ"], attachment),
        }),
        school: rows(&v["listeDocuments"], inbox_document),
        member: rows(&v["listeDocumentsMembre"], inbox_document),
        inbox: rows(&v["listeDocumentsCasier"], inbox_document),
        deposited: rows(&v["listeDocumentsCasierEleve"], inbox_document),
        pending_signatures: rows(&v["listeDocumentsSignatureElecASigner"], inbox_document),
    }
}

fn inbox_document(v: &Value) -> InboxDocument {
    InboxDocument {
        reference: reference(v),
        kind: integer(&v["genreDocumentConsultable"]),
        unread: boolean(&v["estNonLu"]),
        period: optional(&v["periode"], reference),
        class: optional(&v["classe"], reference),
        is_cfg: boolean(&v["estUnCFG"]),
        attachments: rows(
            choose(v, &["listePJ", "listePiecesJointes", "piecesJointes"]),
            attachment,
        ),
    }
}
