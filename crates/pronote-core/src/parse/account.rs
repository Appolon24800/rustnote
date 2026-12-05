use super::*;

fn tab(v: &Value, depth: usize) -> Tab {
    let children = if depth < 32 {
        rows(&v["Onglet"], |node| tab(node, depth + 1))
    } else {
        Vec::new()
    };
    Tab {
        number: unsigned(&v["G"]).unwrap_or_default(),
        children,
    }
}

fn period(v: &Value) -> Period {
    Period {
        reference: reference(v),
        active: boolean(&v["A"]),
        grading_kind: integer(&v["GenreNotation"]),
        start: date(choose(v, &["DateDebut", "dateDebut"])),
        end: date(choose(v, &["DateFin", "dateFin"])),
        publication_date: date(&v["datePublication"]),
    }
}

fn tab_periods(v: &Value) -> TabPeriods {
    TabPeriods {
        tab: unsigned(&v["G"]).unwrap_or_default(),
        periods: rows(&v["listePeriodes"], period),
        default_period: optional(&v["periodeParDefaut"], reference),
    }
}

fn framework(v: &Value) -> Framework {
    Framework {
        reference: reference(v),
        pillars: rows(&v["listePiliers"], super::learning::pillar),
    }
}

fn tab_frameworks(v: &Value) -> TabFrameworks {
    TabFrameworks {
        tab: unsigned(&v["G"]).unwrap_or_default(),
        frameworks: rows(&v["listePaliers"], framework),
    }
}

fn class_history(v: &Value) -> ClassHistory {
    ClassHistory {
        class: group(v),
        current: flag(&v["courant"]),
        with_grades: flag(&v["AvecNote"]),
        with_programme: flag(&v["AvecFiliere"]),
    }
}

fn resource(v: &Value) -> Resource {
    Resource {
        reference: reference(v),
        school: optional(&v["Etablissement"], reference),
        class: optional(&v["classeDEleve"], group),
        attached_class_today: boolean(&v["estClasseRattachementduJour"]),
        class_history: rows(&v["listeClassesHistoriques"], class_history),
        groups: rows(&v["listeGroupes"], group),
        photo: typed(&v["photoBase64"]).as_str().map(str::to_owned),
        has_photo: flag(&v["avecPhoto"]),
        periods: rows(&v["listeOngletsPourPeriodes"], tab_periods),
        frameworks: rows(&v["listeOngletsPourPiliers"], tab_frameworks),
        useful_numbers: refs(&v["listeNumerosUtiles"]),
        exemption_subjects: rows(&v["listeMatieresDeclarationDispense"], subject),
        takes_brevet: boolean(&v["passeLeBrevet"]),
        represented_classes: rows(&v["listeClassesDelegue"], group),
        class_representative: boolean(&v["estDelegue"]),
        board_member: boolean(&v["estMembreCA"]),
        parent_discussions: boolean(&v["avecDiscussionResponsables"]),
        absence_declaration_limit: integer(&v["nbMaxJoursDeclarationAbsence"]),
        short_exemption_limit: integer(&v["nbMaxJoursDeclarationDispCD"]),
        long_exemption_limit: integer(&v["nbMaxJoursDeclarationDispLD"]),
    }
}

fn school_contact(v: &Value) -> SchoolContact {
    SchoolContact {
        reference: reference(v),
        role: string(&v["strInfoComplementaire"]),
        can_message: flag(&v["avecDiscussion"]),
    }
}

fn establishment(v: &Value) -> Establishment {
    Establishment {
        reference: reference(v),
        logo: string(&v["urlLogo"]),
        address: address(typed(&v["Coordonnees"]), true),
        website: string(&typed(&v["Coordonnees"])["SiteInternet"]),
        postal_label: string(&typed(&v["Coordonnees"])["LibellePostal"]),
        has_information: flag(&v["avecInformations"]),
        bullying_contacts_published: flag(&v["avecReferentsHarcelementPublie"]),
        bullying_contacts: rows(&v["listeReferentsHarcelement"], school_contact),
        school_life_contacts: rows(&v["listeReferentsVieScolaire"], school_contact),
    }
}

/// Reads account resources, establishments and tab metadata.
pub fn user(v: &Value) -> User {
    User {
        account: optional(&v["ressource"], resource),
        children: rows(&typed(&v["ressource"])["listeRessources"], resource),
        establishments: establishments(v),
        tabs: rows(&v["listeOnglets"], |node| tab(node, 0)),
        hidden_tabs: list(&v["listeOngletsInvisibles"])
            .filter_map(unsigned)
            .collect(),
        notification_tabs: list(&v["listeOngletsNotification"])
            .filter_map(unsigned)
            .collect(),
        absence_reasons: refs(&v["listeMotifsAbsences"]),
        delay_reasons: refs(&v["listeMotifsRetards"]),
        kiosk_enabled: flag(&v["autorisationKiosque"]),
        settings: data(&v["parametresUtilisateur"]),
        session_permissions: data(&v["autorisationsSession"]),
        permissions: data(&v["autorisations"]),
        disconnect_rules: data(&v["infosDroitDeconnexion"]),
        timetable_grids: list(&v["tabEtablissementsModeleGrille"]).cloned().collect(),
    }
}

fn calendar_export(v: &Value) -> CalendarExport {
    CalendarExport {
        reference: reference(v),
        name: string(&v["nom"]),
        timetable: boolean(&v["exportEDT"]),
        agenda: boolean(&v["exportAgenda"]),
    }
}

/// Reads personal information and calendar settings.
pub fn user_information(v: &Value) -> UserInformation {
    let info = typed(&v["Informations"]);
    UserInformation {
        last_name: string(&info["nom"]),
        given_names: string(&info["prenoms"]),
        salutation: string(&info["civilite"]),
        national_student_number: string(&info["numeroINE"]),
        address: address(info, false),
        email: string(&info["eMail"]),
        phone: string(&info["telephonePortable"]),
        dialling_code: string(&info["indicatifTel"]),
        active_mail: boolean(&v["envoiMailActif"]),
        permissions: data(&v["Autorisations"]),
        calendar_exports: rows(&typed(&v["iCal"])["liste"], calendar_export),
        personal_link: flag(&typed(&v["iCal"])["avecLienPerso"]),
        calendar_agenda: flag(&typed(&v["iCal"])["avecAgenda"]),
        personal_events_only: flag(&typed(&v["iCal"])["avecUniquementMesEvenementsAgenda"]),
        calendar_timetable: flag(&typed(&v["iCal"])["avecEDT"]),
    }
}

fn dietary_item(v: &Value) -> DietaryItem {
    DietaryItem {
        reference: reference(v),
        active: flag(&v["Actif"]),
        food: boolean(&v["estAlimentaire"]),
    }
}

/// Reads a child's school account and permissions.
pub fn child_information(v: &Value) -> ChildInformation {
    ChildInformation {
        national_student_number: string(&v["numeroINE"]),
        login: string(&typed(&v["informationsCompte"])["Identifiant"]),
        has_password: typed(&typed(&v["informationsCompte"])["MotDePasse"])
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        eats_at_school: boolean(&v["mangeALaCantine"]),
        allows_image: boolean(&typed(&v["droitImage"])["autoriser"]),
        allergies_editable: flag(&v["allergiesModifiables"]),
        diet_editable: flag(&v["regimesAlimentairesModifiables"]),
        allergies: rows(&typed(&v["allergies"])["listeAllergenes"], dietary_item),
        dietary_restrictions: rows(&v["restrictionsAlimentaires"], dietary_item),
        projects: refs(&v["listeProjets"]),
        medical: data(&v["infosMedicales"]),
        exit_permission: data(&v["autorisationSortie"]),
    }
}

/// Reads the shared student record when the account can access it.
pub fn student_record(v: &Value) -> StudentRecord {
    StudentRecord {
        identity: optional(&v["Identite"], reference),
        schooling: data(&v["Scolarite"]),
        guardians: refs(&v["Responsables"]),
        project_types: refs(&v["listeTypesProjets"]),
        project_reasons: refs(&v["listeMotifsProjets"]),
        certifications: refs(&v["listeAttestations"]),
        memos: refs(&v["listeMemosEleves"]),
    }
}

fn timetable_resource(v: &Value) -> TimetableResource {
    TimetableResource {
        reference: reference(v),
        has_resource: flag(&v["avecRessource"]),
    }
}

/// Reads the timetable presence domains.
pub fn presence_domain(v: &Value) -> PresenceDomain {
    PresenceDomain {
        cycles: string(&v["Domaine"]),
        days: string(&v["joursPresence"]),
        message: string(&v["message"]),
    }
}

/// Reads the school contact records returned with user parameters.
pub fn establishments(v: &Value) -> Vec<Establishment> {
    rows(&v["listeInformationsEtablissements"], establishment)
}

/// Reads the timetable resource choices.
pub fn timetable_resources(v: &Value) -> Vec<TimetableResource> {
    rows(&v["listeRessources"], timetable_resource)
}

/// Reads period choices from the shared selector.
pub fn periods(v: &Value) -> Vec<Period> {
    rows(
        choose(v, &["listePeriodes", "ListePeriodes", "periodes"]),
        period,
    )
}

/// Reads the shared framework selector.
pub fn frameworks(v: &Value) -> Vec<Framework> {
    rows(&v["listePaliers"], framework)
}
