use super::*;

fn news_category(v: &Value) -> NewsCategory {
    NewsCategory {
        reference: reference(v),
        default: flag(&v["estDefaut"]),
    }
}

fn survey_question(v: &Value) -> SurveyQuestion {
    SurveyQuestion {
        reference: reference(v),
        prompt: rich(choose(v, &["question", "intitule", "L"])),
        response_mode: integer(&v["genreReponse"]),
        choices: refs(choose(v, &["listeChoix", "listeReponses"])),
        answer: data(&v["reponse"]),
    }
}

fn survey(v: &Value) -> Survey {
    Survey {
        questions: rows(&v["listeQuestions"], survey_question),
    }
}

pub(super) fn news_item(v: &Value) -> NewsItem {
    NewsItem {
        reference: reference(v),
        category: optional(choose(v, &["nature", "categorie"]), reference),
        body: rich(choose(v, &["contenu", "texte"])),
        author: named_reference(choose(v, &["auteur", "expediteur"])),
        published_at: datetime(choose(v, &["datePublication", "date"])),
        expires_at: datetime(&v["dateFin"]),
        read: flag(&v["lue"]),
        audience_kind: integer(&v["genrePublic"]),
        audience: data(&v["public"]),
        attachments: rows(
            choose(v, &["listeFichiers", "ListePieceJointe"]),
            attachment,
        ),
        survey: (!typed(&v["listeQuestions"]).is_null()).then(|| survey(v)),
    }
}

fn news_mode(v: &Value) -> NewsMode {
    NewsMode {
        kind: integer(&v["G"]),
        items: rows(&v["listeActualites"], news_item),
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
        participant_message: optional(&v["messagePourParticipants"], reference),
        window_message: optional(&v["messageFenetre"], reference),
        labels: refs(&v["listeEtiquettes"]),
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
    Message {
        reference: reference(v),
        sender: named_reference(choose(v, &["expediteur", "auteur", "initiateur"])),
        body: rich(choose(v, &["contenu", "texte"])),
        sent_at: datetime(choose(v, &["date", "libelleDate"])),
        read: flag(&v["lu"]),
        attachments: rows(
            choose(v, &["listeFichiers", "ListePieceJointe"]),
            attachment,
        ),
    }
}

/// Reads message rows and reply actions, or a stale-discussion error.
pub fn messages(v: &Value) -> Messages {
    Messages {
        items: rows(&v["listeMessages"], message),
        reply_actions: refs(&v["listeBoutons"]),
        read_count: integer(&v["nbMarquerLu"]),
        refresh_error: string(&v["messageErreurActualisation"]),
    }
}

fn messaging_day(v: &Value) -> MessagingDay {
    MessagingDay {
        day: integer(&v["jour"]),
        enabled: flag(&v["actif"]),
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
        title: rich(&v["titre"]),
        message: rich(&v["message"]),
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
