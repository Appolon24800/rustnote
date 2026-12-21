use super::*;

pub(super) fn school_event(v: &Value) -> SchoolEvent {
    SchoolEvent {
        reference: reference(v),
        kind: event_kind(&v["G"]),
        starts_at: datetime(choose(v, &["dateDebut", "date"])),
        ends_at: datetime(&v["dateFin"]),
        requested_at: datetime(&v["dateDemande"]),
        duration: number(&v["duree"]),
        hours: string(&v["NbrHeures"]),
        days: number(&v["NbrJours"]),
        open: boolean(&v["ouverte"]),
        settled: boolean(&v["reglee"]),
        justified: boolean(&v["justifie"]),
        reason_unknown: flag(&v["estMotifNonEncoreConnu"]),
        parent_must_justify: flag(&v["aJustifierParParents"]),
        justification_state: integer(&v["etatJustification"]),
        justification: string(&v["justification"]),
        reasons: refs(&v["listeMotifs"]),
        subject: optional(&v["matiere"], subject),
        exemption: string(&v["strGenreDispense"]),
        nature: optional(&v["nature"], reference),
        nature_acknowledgment: boolean(&typed(&v["nature"])["estAvecARParent"]),
        decision_by: optional(&v["decideur"], reference),
        decision_role: optional(&typed(&v["decideur"])["fonction"], reference),
        requested_by: optional(&v["demandeur"], reference),
        request_role: optional(&typed(&v["demandeur"])["fonction"], reference),
        incident: flag(&v["estLieAUnIncident"]),
        exclusion: flag(&v["estUneExclusion"]),
        comment: rich(&v["commentaire"]),
        circumstances: rich(&v["circonstances"]),
        documents: rows(&v["documentsCirconstances"], attachment),
        justification_documents: rows(&v["documents"], attachment),
        message: string(&v["message"]),
        can_edit: boolean(&v["avecSaisie"]),
        parent_acknowledged: boolean(&v["parentAAccuseDeReception"]),
        access_restriction: data(&v["interditAcces"]),
        page: optional(&v["page"], page_target),
    }
}

fn subject_attendance(v: &Value) -> SubjectAttendance {
    SubjectAttendance {
        subject: subject(v),
        group: integer(&v["regroupement"]),
        parent_group: integer(&v["dansRegroupement"]),
        parent: optional(&v["pere"], reference),
        attended_seconds: integer(&v["suivi"]),
        absent_seconds: integer(&v["absence"]),
        excluded_lesson_seconds: integer(&v["excluCours"]),
        excluded_school_seconds: integer(&v["excluEtab"]),
    }
}

fn attendance_total(v: &Value) -> AttendanceTotal {
    AttendanceTotal {
        kind: event_kind(&v["G"]),
        total: integer(&v["NombreTotal"]),
        unjustified: integer(&v["NombreNonJustifie"]),
        hours: string(&v["NbrHeures"]),
    }
}

/// Reads attendance and discipline events with totals and permissions.
pub fn attendance(v: &Value) -> Attendance {
    Attendance {
        events: rows(&v["listeAbsences"], school_event),
        subjects: rows(&v["Matieres"], subject_attendance),
        totals: rows(&v["listeRecapitulatifs"], attendance_total),
        sanctions: refs(&v["listeSanctionUtilisateur"]),
        declaration_limit: integer(&v["nbMaxJoursDeclarationAbsence"]),
        permissions: data(&v["autorisations"]),
        message: string(&v["message"]),
    }
}

fn convocation(v: &Value) -> Convocation {
    Convocation {
        reference: reference(v),
        starts_at: datetime(choose(v, &["dateDebut", "DateDebut", "date"])),
        ends_at: datetime(choose(v, &["dateFin", "DateFin"])),
        reason: optional(choose(v, &["motif", "nature"]), reference),
        location: named_reference(&v["lieu"]),
        comment: rich(&v["commentaire"]),
    }
}

fn menu_tag(v: &Value) -> MenuTag {
    MenuTag {
        reference: reference(v),
        colour: string(&v["couleur"]),
    }
}

fn food(v: &Value) -> Food {
    Food {
        reference: reference(v),
        labels: rows(&v["listeLabelsAlimentaires"], menu_tag),
        allergens: refs(&v["listeAllergenesAlimentaire"]),
    }
}

fn dish(v: &Value) -> DishCategory {
    DishCategory {
        kind: integer(&v["G"]),
        foods: rows(&v["ListeAliments"], food),
    }
}

fn meal(v: &Value) -> Meal {
    Meal {
        reference: reference(v),
        courses: rows(&v["ListePlats"], dish),
    }
}

pub(super) fn menu_day(v: &Value) -> MenuDay {
    MenuDay {
        date: date(&v["Date"]),
        meals: rows(&v["ListeRepas"], meal),
    }
}

/// Reads meal days, their courses, allergens and food labels.
pub fn menus(v: &Value) -> Menus {
    Menus {
        days: rows(&v["ListeJours"], menu_day),
        allergens: rows(&v["ListeAllergenes"], menu_tag),
        labels: rows(&v["Listelabels"], menu_tag),
        has_lunch: flag(&v["AvecRepasMidi"]),
        has_dinner: flag(&v["AvecRepasSoir"]),
        presence_domain: string(&v["DomaineDePresence"]),
    }
}

fn teaching_subject(v: &Value) -> TeachingSubject {
    TeachingSubject {
        subject: subject(v),
        hours: string(&v["volumeHoraire"]),
    }
}

fn staff_member(v: &Value) -> StaffMember {
    StaffMember {
        teacher: teacher(v),
        homeroom: boolean(&v["estProfesseurPrincipal"]),
        role: string(choose(v, &["fonction", "role"])),
        subjects: rows(&v["matieres"], teaching_subject),
    }
}

pub(super) fn agenda_item(v: &Value) -> AgendaItem {
    AgendaItem {
        reference: reference(v),
        starts_at: datetime(choose(v, &["DateDebut", "dateDebut"])),
        ends_at: datetime(choose(v, &["DateFin", "dateFin"])),
        published_at: datetime(&v["datePublication"]),
        comment: rich(&v["Commentaire"]),
        colour: string(choose(v, &["CouleurCellule", "couleur"])),
        class_council: flag(&v["estConseilClasse"]),
        recurring: flag(&v["estPeriodique"]),
        all_day: flag(&v["journeeEntiere"]),
        attachments: rows(&v["listeFichiers"], attachment),
        students: refs(&v["listeEleves"]),
    }
}

/// Reads agenda events, families and the forecast range.
pub fn agenda(v: &Value) -> Agenda {
    Agenda {
        items: rows(&v["ListeEvenements"], agenda_item),
        categories: rows(&v["listeFamilles"], menu_tag),
        days_in_month: refs(&v["listeJourDansMois"]),
        forecast_start: date(&v["dateDebutPrevisionnel"]),
        forecast_end: date(&v["dateFinPrevisionnel"]),
        calendar_export: boolean(&v["AvecExportiCal"]),
        calendar_options: data(&v["ParametreExportiCal"]),
        classes: rows(&v["ListeClassesGroupes"], group),
    }
}

fn appointment(v: &Value) -> Appointment {
    Appointment {
        reference: reference(v),
        starts_at: datetime(choose(v, &["dateDebut", "DateDebut", "date"])),
        ends_at: datetime(choose(v, &["dateFin", "DateFin"])),
        location: optional(&v["lieu"], room),
        participants: refs(&v["listeParticipants"]),
        comment: rich(&v["commentaire"]),
    }
}

/// Reads appointments, available rooms and the contact number.
pub fn appointments(v: &Value) -> Appointments {
    Appointments {
        items: rows(&v["listeRDV"], appointment),
        locations: rows(&v["lieux"], room),
        phone: string(&v["telephone"]),
        dialling_code: string(&v["indTelephone"]),
    }
}

fn useful_link(v: &Value) -> UsefulLink {
    UsefulLink {
        label: string(&v["L"]).unwrap_or_default(),
        url: string(&v["url"]),
        comment: rich(&v["commentaire"]),
    }
}

fn remote_day(v: &Value) -> RemoteDay {
    RemoteDay {
        date: date(&v["date"]),
        on_site: flag(&v["enEtablissement"]),
        remote: flag(&v["aDistance"]),
        all_day: flag(&v["jourEntier"]),
        lessons: string(&v["setOfDJCours"]),
        work_slots: string(&v["setOfDJTravaille"]),
        meetings: rows(&v["listeVisios"], super::learning::meeting),
    }
}

fn exam(v: &Value) -> Exam {
    Exam {
        reference: reference(v),
        subject: optional(&v["matiere"], subject),
        starts_at: datetime(&v["dateDebut"]),
        ends_at: datetime(&v["dateFin"]),
        colour: string(&v["couleur"]),
        rooms: rows(&v["listeSalles"], room),
    }
}

/// Reads the home dashboard and its resource previews.
pub fn home(v: &Value) -> Home {
    let widgets = [
        "ListeCours",
        "travailAFaire",
        "notes",
        "competences",
        "vieScolaire",
        "agenda",
        "actualites",
        "discussions",
        "menuDeLaCantine",
        "conseilDeClasse",
        "devoirSurveille",
        "documentsASigner",
        "enseignementADistance",
        "lienUtile",
        "kiosque",
        "elections",
        "QCM",
        "penseBete",
        "partenaireCDI",
        "casier",
        "voteElecMembreBureau",
        "voteElecElecteur",
    ]
    .into_iter()
    .map(|key| {
        (
            key.to_owned(),
            match typed(&v[key]) {
                Value::Null => WidgetPresence::Absent,
                Value::Object(object) if object.is_empty() => WidgetPresence::Placeholder,
                _ => WidgetPresence::Supplied,
            },
        )
    })
    .collect();
    Home {
        date: date(&v["dateSelectionnee"]),
        requested_date: None,
        next_date: date(&v["prochaineDate"]),
        widgets,
        child: None,
        timetable: timetable(v),
        homework: homework(typed(&v["travailAFaire"])),
        grades: grades(typed(&v["notes"])),
        grade_page: optional(&typed(&v["notes"])["page"], page_target),
        evaluations: evaluations(typed(&v["competences"])),
        evaluation_page: optional(&typed(&v["competences"])["page"], page_target),
        attendance: rows(&typed(&v["vieScolaire"])["listeAbsences"], school_event),
        attendance_label: string(&typed(&v["vieScolaire"])["L"]),
        agenda: rows(&typed(&v["agenda"])["listeEvenements"], agenda_item),
        news: news(typed(&v["actualites"]))
            .modes
            .into_iter()
            .filter(|mode| mode.kind == Some(0))
            .flat_map(|mode| mode.items)
            .collect(),
        discussions: rows(
            &typed(&v["discussions"])["listeMessagerie"],
            super::communication::discussion,
        ),
        menus: rows(&typed(&v["menuDeLaCantine"])["ListeJours"], menu_day),
        class_council: optional(&v["conseilDeClasse"], agenda_item),
        exams: rows(&typed(&v["devoirSurveille"])["listeDS"], exam),
        documents_to_sign: integer(
            &typed(&v["documentsASigner"])["nombreDocumentsDocumentsSignatures"],
        ),
        remote_learning: flag(&typed(&v["enseignementADistance"])["actif"]),
        remote_days: rows(&typed(&v["enseignementADistance"])["jours"], remote_day),
        useful_links_title: string(&typed(&v["lienUtile"])["titre"]),
        useful_links: rows(&typed(&v["lienUtile"])["listeLiens"], useful_link),
        kiosk_enabled: flag(&v["autorisationKiosque"]),
        kiosk_resources: kiosk(v),
        elections: refs(&typed(&v["elections"])["listeElections"]),
        quizzes: refs(&typed(&v["QCM"])["listeExecutionsQCM"]),
        memo: rich(&typed(&v["penseBete"])["libelle"]),
        outside_connection_hours: flag(&v["estDansUnePeriodeDeDeconnexion"]),
        disconnect_rules: data(&v["infosDroitDeconnexion"]),
        other_widgets: ["partenaireCDI", "voteElecMembreBureau", "voteElecElecteur"]
            .into_iter()
            .filter_map(|key| Some((key.into(), v.get(key)?.clone())))
            .collect(),
    }
}

/// Reads resources from the shared home and digital textbooks kiosk response.
pub fn kiosk(v: &Value) -> Vec<KioskResource> {
    rows(&typed(&v["kiosque"])["listeRessources"], |v| {
        KioskResource {
            reference: reference(v),
            title: string(&v["titre"]),
            publisher: string(&v["editeur"]),
            description: rich(&v["description"]),
            has_link: boolean(&v["avecLien"]),
            supported_actions: string(&v["apiSupport"]),
            link: string(choose(v, &["url", "lien", "URL", "Lien"])),
        }
    })
}

fn event_kind(v: &Value) -> SchoolEventKind {
    match integer(v) {
        Some(13) => SchoolEventKind::Absence,
        Some(14) => SchoolEventKind::Delay,
        Some(15) => SchoolEventKind::Exclusion,
        Some(40) => SchoolEventKind::Exemption,
        Some(41) => SchoolEventKind::Punishment,
        Some(42) => SchoolEventKind::Sanction,
        Some(71) => SchoolEventKind::ProtectiveMeasure,
        Some(kind) => SchoolEventKind::Other(kind),
        None => SchoolEventKind::Unspecified,
    }
}

/// Reads the school's summons list when published.
pub fn convocations(v: &Value) -> Vec<Convocation> {
    rows(&v["listeConvocations"], convocation)
}

/// Reads staff and the subjects and teaching hours associated with each person.
pub fn teaching_staff(v: &Value) -> Vec<StaffMember> {
    rows(&v["liste"], staff_member)
}
