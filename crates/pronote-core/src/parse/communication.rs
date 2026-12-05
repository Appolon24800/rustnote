use super::*;

fn news_category(v: &Value) -> NewsCategory {
    NewsCategory {
        reference: reference(v),
        default: flag(&v["estDefaut"]),
    }
}

fn news_component(v: &Value) -> NewsComponent {
    NewsComponent {
        reference: reference(v),
        title: rich(&v["titre"]),
        body: html(&v["texte"]),
        attachments: rows(&v["listePiecesJointes"], attachment),
        response_mode: integer(&v["genreReponse"]),
        choices: refs(&v["listeChoix"]),
        answer: data(&v["reponse"]),
        acknowledges: boolean(&v["avecAR"]),
    }
}

/// Reads display components and recipient options from a news detail payload.
pub fn news_details(v: &Value) -> NewsDetails {
    let v = typed(v);
    NewsDetails {
        components: rows(&v["listeQuestions"], news_component),
        audience_options: data(&v["listeModalitesParPublic"]),
    }
}

pub(crate) fn news_item(v: &Value) -> NewsItem {
    NewsItem {
        reference: reference(v),
        category: optional(choose(v, &["nature", "categorie"]), reference),
        preview: rich(&v["informationListeContenu"]),
        author: named_reference(&v["elmauteur"]),
        published_at: datetime(&v["dateDebut"]),
        expires_at: datetime(&v["dateFin"]),
        read: flag(&v["lue"]),
        audience_kind: integer(&v["genrePublic"]),
        audience: v["public"].clone(),
        is_survey: flag(&v["estSondage"]),
        details: typed(&v["listeQuestions"])
            .is_array()
            .then(|| news_details(v)),
        action: Some(crate::repository::ActionHandle::unbound(v)),
    }
}

fn news_mode(v: &Value) -> NewsMode {
    NewsMode {
        kind: integer(&v["G"]),
        items: rows(&v["listeActualites"], |row| {
            let mut item = news_item(row);
            if let Some(action) = &mut item.action {
                action.mode = integer(&v["G"]);
            }
            item
        }),
    }
}

/// Reads announcement categories, available modes, and their news and surveys.
pub fn news(v: &Value) -> News {
    News {
        categories: rows(
            choose(v, &["listeNatures", "listeCategories"]),
            news_category,
        ),
        modes: rows(&v["listeModesAff"], news_mode),
        messaging_disabled: flag(&v["messagerieDesactivee"]),
        variant: integer(&v["genreRequeteActualite"]),
    }
}

pub(super) fn discussion(v: &Value) -> Discussion {
    Discussion {
        reference: reference(v),
        subject: string(&v["objet"]).unwrap_or_default(),
        is_discussion: flag(&v["estUneDiscussion"]),
        message_count: integer(&v["nombreMessages"]),
        unread_count: integer(&v["nbNonLus"]),
        can_reply: flag(&v["avecReponse"]),
        read: flag(&v["lu"]),
        closed: flag(&v["ferme"]),
        can_close: flag(&v["fermable"]),
        can_rename: flag(&v["avecModifObjet"]),
        non_owned: flag(&v["estNonPossede"]),
        depth: integer(&v["profondeur"]),
        parent_index: integer(&v["indicePere"]),
        initiator: named_reference(&v["initiateur"]),
        audience: string(&v["public"]),
        audience_count: integer(&v["nbPublic"]),
        date_label: string(&v["libelleDate"]),
        date: datetime(&v["libelleDate"]),
        possessions: refs(&v["listePossessionsMessages"]),
        latest_possession: optional(&v["dernierPossessionMessage"], reference),
        participant_message: typed(&v["messagePourParticipants"])
            .is_object()
            .then(|| reference(&v["messagePourParticipants"])),
        participant_permission: typed(&v["messagePourParticipants"]).as_bool(),
        window_message: optional(&v["messageFenetre"], reference),
        labels: refs(&v["listeEtiquettes"]),
        action: Some(crate::repository::ActionHandle::unbound(v)),
    }
}

/// Reads discussion rows, keeping their possessions and nesting.
pub fn discussions(v: &Value) -> Discussions {
    Discussions {
        rows: rows(&v["listeMessagerie"], discussion),
        labels: refs(&v["listeEtiquettes"]),
        disabled: flag(&v["messagerieDesactivee"]),
    }
}

fn message(v: &Value) -> Message {
    let is_html = boolean(&v["estHTML"]);
    Message {
        reference: reference(v),
        sent_by_me: boolean(&v["emetteur"]),
        body: match is_html {
            Some(true) => html(&v["contenu"]),
            Some(false) => plain(&v["contenu"]),
            None => rich(&v["contenu"]),
        },
        sent_at: datetime(&v["date"]),
        date_label: string(&v["libelleDate"]),
        is_html,
        source: optional(&v["messageSource"], reference),
        possession: optional(&v["possessionMessage"], reference),
        participants: [string(&v["public_gauche"]), string(&v["public_droite"])],
        participant_hint: string(&v["hint_droite"]),
        is_aside: boolean(&v["estUnAparte"]),
        non_owned: boolean(&v["estNonPossede"]),
        read: flag(&v["lu"]),
        attachments: rows(&v["listeDocumentsJoints"], attachment),
    }
}

/// Reads message rows and reply actions, or a stale-discussion error.
pub fn messages(v: &Value) -> Messages {
    Messages {
        items: rows(&v["listeMessages"], message),
        reply_actions: rows(&v["listeBoutons"], |row| ReplyAction {
            reference: reference(row),
            action: Some(crate::repository::ActionHandle::unbound(row)),
        }),
        possession_count: integer(&v["nbPossessionsMessage"]),
        reply_context: optional(&v["messagePourReponse"], |row| ReplyContext {
            reference: reference(row),
            recipient_count: integer(&row["nbDestinataires"]),
            action: Some(crate::repository::ActionHandle::unbound(row)),
        }),
        read_count: integer(&v["nbMarquerLu"]),
        refresh_error: string(&v["messageErreurActualisation"]),
    }
}

fn messaging_day(v: &Value) -> MessagingDay {
    MessagingDay {
        day: integer(&v["jour"]),
        enabled: flag(&v["actif"]),
        holiday: flag(&v["estJourFerie"]),
    }
}

/// Reads messaging schedules and the automatic reply.
pub fn messaging_preferences(v: &Value) -> MessagingPreferences {
    MessagingPreferences {
        only_parent_or_student: boolean(&v["uniquementParentEleve"]),
        before: integer(&v["heureAvant"]),
        after: integer(&v["heureApres"]),
        working_days: rows(&v["listeJoursOuvres"], messaging_day),
        non_working_days: rows(&v["listeJoursNonOuvres"], messaging_day),
        automatic_reply: rich(&v["messageAuto"]),
    }
}

fn notification(v: &Value) -> Notification {
    Notification {
        id: string(&v["id"]).unwrap_or_default(),
        kind: integer(&v["type"]),
        action: integer(&v["action"]),
        count: integer(&v["compteur"]),
        title: html(&v["titre"]),
        message: html(&v["message"]),
        modalities: string(&v["modalites"]),
    }
}

fn notification_section(v: &Value) -> NotificationSection {
    NotificationSection {
        id: string(&v["ident"]).unwrap_or_default(),
        label: string(&v["L"]).unwrap_or_default(),
        items: rows(&v["liste"], notification),
    }
}

/// Reads the notification badge and sections.
pub fn notification_centre(v: &Value) -> NotificationCentre {
    NotificationCentre {
        count: integer(&v["nbNotifs"]),
        sections: rows(&v["liste"], notification_section),
    }
}
