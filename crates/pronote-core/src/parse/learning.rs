use super::*;

fn lesson(v: &Value) -> Lesson {
    let mut subjects = Vec::new();
    let mut teachers = Vec::new();
    let mut rooms = Vec::new();
    let mut groups = rows(&v["listeGroupes"], group);
    let mut other_resources = Vec::new();
    for row in list(&v["ListeContenus"]).map(typed) {
        if !row.is_object() {
            log::warn!("expected PRONOTE lesson resource");
            continue;
        }
        match integer(&row["G"]) {
            Some(16) => subjects.push(subject(row)),
            Some(3) => teachers.push(teacher(row)),
            Some(17) => rooms.push(room(row)),
            Some(1 | 2 | 4 | 60) => groups.push(group(row)),
            _ => other_resources.push(reference(row)),
        }
    }
    let status_label = string(&v["Statut"]);
    let cancelled = any_flag(v, &["estAnnule", "CoursAnnule"]);
    let modified = any_flag(v, &["estModifie", "coursModifie", "estDeplace"]);
    let online = flag(&v["aDistance"]);
    let status = match (cancelled, modified, online, status_label.as_deref()) {
        (true, _, _, _) => LessonStatus::Cancelled,
        (_, true, _, _) => LessonStatus::Modified,
        (_, _, true, _) => LessonStatus::Online,
        (_, _, _, Some(label)) if !label.is_empty() => LessonStatus::Notice(label.into()),
        _ => LessonStatus::Normal,
    };
    Lesson {
        reference: reference(v),
        starts_at: datetime(&v["DateDuCours"]),
        ends_at: datetime(&v["DateDuCoursFin"]),
        slot: integer(&v["place"]),
        slot_count: integer(&v["duree"]),
        colour: string(&v["CouleurFond"]),
        subjects,
        teachers,
        rooms,
        groups,
        other_resources,
        status,
        status_label,
        cancelled,
        modified,
        online,
        meetings: rows(&v["listeVisios"], meeting),
        replacement: integer(&v["G"]) == Some(2),
        status_flags: flags(v, |key| key.starts_with("est") || key.starts_with("avec")),
        log: optional(&v["cahierDeTextes"], reference),
        log_categories: refs(&typed(&v["cahierDeTextes"])["originesCategorie"]),
        has_content: flag(&v["AvecCdT"]),
        has_homework: flag(&v["AvecTafPublie"]),
        detail_key: None,
        action: optional(
            &v["cahierDeTextes"],
            crate::repository::ActionHandle::unbound,
        ),
    }
}

pub(super) fn meeting(v: &Value) -> VideoMeeting {
    VideoMeeting {
        reference: reference(v),
        label: string(&v["libelleLien"]),
        url: string(&v["url"]),
        comment: string(&v["commentaire"]),
    }
}

fn any_flag(v: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|key| flag(&v[*key]))
}

fn school_break(v: &Value) -> Break {
    Break {
        label: string(&v["L"]).unwrap_or_default(),
        slot: integer(&v["place"]),
    }
}

fn timetable_day(v: &Value) -> TimetableDay {
    TimetableDay {
        cycle_day: integer(&v["jourCycle"]),
        week: integer(&v["numeroSemaine"]),
        lunch: optional(&typed(&v["DP"])["midi"], |marker| TimetableMarker {
            icon: optional(&marker["icone"], |icon| MarkerIcon {
                text: string(&icon["text"]),
                check: boolean(&icon["check"]),
                delete: boolean(&icon["delete"]),
            }),
            hint: string(&marker["hint"]),
        }),
        details: v.clone(),
    }
}

/// Reads and sorts lessons from the timetable or home page.
pub fn timetable(v: &Value) -> Timetable {
    let mut lessons = rows(&v["ListeCours"], lesson);
    lessons.sort_by_key(|lesson| (lesson.starts_at, lesson.slot));
    Timetable {
        lessons,
        cycle_day: integer(&v["jourCycleSelectionne"]),
        current_slot: integer(&v["placeCourante"]),
        first_slot: integer(&v["premierePlaceHebdoDuJour"]),
        lunch_start: integer(&v["debutDemiPensionHebdo"]),
        lunch_end: integer(&v["finDemiPensionHebdo"]),
        has_cancelled_lessons: flag(&v["avecCoursAnnule"]),
        breaks: rows(&v["recreations"], school_break),
        grid_preferences: data(&v["prefsGrille"]),
        attendance_overlay: rows(&typed(&v["absences"])["joursCycle"], timetable_day),
        slots: Vec::new(),
    }
}

/// Reads slot bounds from the instance calendar. A missing end grid uses
/// the next slot's start, as in the mobile timetable.
pub fn slot_boundaries(params: &Value) -> Vec<SlotBoundary> {
    let general = typed(&params["General"]);
    let starts = typed(&general["ListeHeures"])
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let ends = typed(&general["ListeHeuresFin"]).as_array();
    starts
        .iter()
        .enumerate()
        .map(|(index, start)| SlotBoundary {
            start: time(&typed(start)["L"]),
            end: match ends {
                Some(ends) => ends.get(index),
                None => starts.get(index + 1),
            }
            .and_then(|row| time(&typed(row)["L"])),
        })
        .collect()
}

/// Applies the instance grid to lessons that do not publish their own end time.
pub fn apply_slot_boundaries(
    timetable: &mut Timetable,
    slots: Vec<SlotBoundary>,
    slots_per_day: Option<i64>,
) {
    for lesson in &mut timetable.lessons {
        if lesson.ends_at.is_some() {
            continue;
        }
        lesson.ends_at = (|| {
            let start = lesson.starts_at?;
            let width = slots_per_day.filter(|width| *width > 0)?;
            let first = lesson.slot.filter(|slot| *slot >= 0)? % width;
            let length = lesson.slot_count.filter(|length| *length > 0)?;
            let last = first.checked_add(length - 1)?;
            if last >= width {
                return None;
            }
            let index = usize::try_from(last).ok()?;
            let time = slots.get(index)?.end?;
            let end = start.date().and_time(time);
            (end > start).then_some(end)
        })();
    }
    timetable.slots = slots;
}

fn content_entry(v: &Value) -> ContentEntry {
    ContentEntry {
        reference: reference(v),
        description: rich(&v["descriptif"]),
        category: optional(&v["categorie"], reference),
        category_icon: string(&typed(&v["categorie"])["libelleIcone"]),
        themes: rows(&v["ListeThemes"], theme),
        theme_label: string(&v["libelleCBTheme"]),
        pathway: (typed(&v["parcoursEducatif"]).as_i64() != Some(-1))
            .then(|| optional(&v["parcoursEducatif"], reference))
            .flatten(),
        attachments: rows(&v["ListePieceJointe"], attachment),
        quizzes: refs(&typed(&v["training"])["ListeExecutionsQCM"]),
    }
}

fn lesson_content(v: &Value) -> LessonContent {
    LessonContent {
        reference: reference(v),
        course: optional(&v["cours"], reference),
        locked: flag(&v["verrouille"]),
        starts_at: datetime(&v["Date"]),
        ends_at: datetime(&v["DateFin"]),
        homework_date: date(&v["dateTAF"]),
        subject: optional(&v["Matiere"], subject),
        colour: string(&v["CouleurFond"]),
        groups: rows(&v["listeGroupes"], group),
        teachers: rows(&v["listeProfesseurs"], teacher),
        entries: rows(&v["listeContenus"], content_entry),
        curriculum: refs(&v["listeElementsProgrammeCDT"]),
    }
}

/// Reads lesson content and pedagogical resource selectors.
pub fn lesson_log(v: &Value) -> LessonLog {
    LessonLog {
        entries: rows(&v["ListeCahierDeTextes"], lesson_content),
        resources: rows(
            &typed(&v["ListeRessourcesPedagogiques"])["listeRessources"],
            |row| PedagogicalResource {
                reference: reference(&row["ressource"]),
                date: datetime(&row["date"]),
                subject: optional(&row["matiere"], subject),
                themes: rows(&row["ListeThemes"], theme),
                forum: flag(&row["estForumPeda"]),
            },
        ),
        subjects: rows(
            &typed(&v["ListeRessourcesPedagogiques"])["listeMatieres"],
            subject,
        ),
        homework: homework(v),
    }
}

fn assignment(v: &Value) -> Homework {
    Homework {
        reference: reference(v),
        description: rich(&v["descriptif"]),
        formatted: flag(&v["avecMiseEnForme"]),
        due: date(choose(v, &["PourLe", "pourLe"])),
        assigned: date(choose(v, &["DonneLe", "donneLe"])),
        lesson_date: date(&v["dateCDT"]),
        done: boolean(&v["TAFFait"]),
        has_submission: flag(&v["avecRendu"]),
        can_submit: flag(&v["peuRendre"]),
        submission_kind: integer(&v["genreRendu"]),
        is_quiz: !v["executionQCM"].is_null(),
        difficulty: integer(&v["niveauDifficulte"]),
        duration: number(&v["duree"]),
        order: integer(&v["ordre"]),
        subject: optional(choose(v, &["Matiere", "matiere"]), subject),
        colour: string(&v["CouleurFond"]),
        text_colour: string(&v["couleurTexte"]),
        audience: string(&v["nomPublic"]),
        log: optional(&v["cahierDeTextes"], reference),
        course: optional(&v["cours"], reference),
        teachers: rows(&v["listeProfesseurs"], teacher),
        attachments: rows(
            choose(v, &["ListePieceJointe", "listeDocumentJoint"]),
            attachment,
        ),
        themes: rows(&v["ListeThemes"], theme),
        theme_label: string(&v["libelleCBTheme"]),
        action: Some(crate::repository::ActionHandle::unbound(v)),
    }
}

fn grade(v: &Value) -> Grade {
    Grade {
        reference: reference(v),
        subject: optional(choose(v, &["matiere", "service"]), subject),
        service: optional(&v["service"], reference),
        period: optional(&v["periode"], reference),
        quiz: optional(&v["executionQCM"], |row| GradedQuiz {
            execution: reference(row),
            quiz: optional(&row["QCM"], reference),
            published: boolean(&row["estEnPublication"]),
            finished: boolean(&row["estFini"]),
            correction_published: boolean(&row["publierCorrige"]),
            correction_mode: integer(&row["modeDiffusionCorrige"]),
            has_file: boolean(&row["fichierDispo"]),
        }),
        date: date(&v["date"]),
        mark: grade_value(&v["note"]),
        scale: grade_value(&v["bareme"]),
        default_scale: grade_value(&v["baremeParDefaut"]),
        class_average: grade_value(&v["moyenne"]),
        maximum: grade_value(&v["noteMax"]),
        minimum: grade_value(&v["noteMin"]),
        coefficient: number(&v["coefficient"]),
        comment: rich(&v["commentaire"]),
        themes: rows(&v["ListeThemes"], theme),
        group: flag(&v["estEnGroupe"]),
        optional: flag(&v["estFacultatif"]),
        bonus: flag(&v["estBonus"]),
        out_of_twenty: flag(&v["estRamenerSur20"]),
    }
}

fn averages(v: &Value) -> Averages {
    Averages {
        student: grade_value(choose(v, &["moyEleve", "moyGenerale", "MoyenneEleve"])),
        class: grade_value(choose(
            v,
            &["moyClasse", "moyGeneraleClasse", "MoyenneClasse"],
        )),
        minimum: grade_value(choose(v, &["moyMin", "MoyenneMin", "MoyenneInf"])),
        maximum: grade_value(choose(v, &["moyMax", "MoyenneMax", "MoyenneSup"])),
        scale: grade_value(choose(
            v,
            &["baremeMoyEleve", "baremeMoyGenerale", "Bareme"],
        )),
        default_scale: grade_value(choose(
            v,
            &[
                "baremeMoyEleveParDefaut",
                "baremeMoyGeneraleParDefaut",
                "baremeParDefaut",
            ],
        )),
        median: grade_value(&v["MoyenneMediane"]),
    }
}

fn subject_average(v: &Value) -> SubjectAverage {
    service_at_depth(v, 0)
}

fn service_at_depth(v: &Value, depth: u8) -> SubjectAverage {
    SubjectAverage {
        subject: subject(v),
        averages: averages(v),
        group: flag(&v["estServiceEnGroupe"]),
        class: optional(&v["classe"], group),
        group_context: optional(&v["groupe"], group),
        services: if depth < 32 {
            rows(&v["services"], |row| service_at_depth(row, depth + 1))
        } else {
            Vec::new()
        },
    }
}

/// Reads grades and joins assignments to their corresponding subject service.
pub fn grades(v: &Value) -> Grades {
    let subjects = rows(&v["listeServices"], subject_average);
    let mut assignments = rows(&v["listeDevoirs"], grade);
    for assignment in &mut assignments {
        if let Some(service) = &assignment.service {
            if let Some(found) = subjects
                .iter()
                .find(|row| !service.id.is_empty() && row.subject.reference.id == service.id)
            {
                assignment.subject = Some(found.subject.clone());
            }
        }
    }
    assignments.sort_by_key(|grade| std::cmp::Reverse(grade.date));
    Grades {
        assignments,
        subjects,
        overall: averages(v),
        assignment_details: flag(&v["avecDetailDevoir"]),
        subject_details: flag(&v["avecDetailService"]),
    }
}

/// Reads the native-text versions of the average formula.
pub fn average_formula(v: &Value) -> AverageFormula {
    AverageFormula {
        formula: html(&v["FormuleHTML"]),
        legend: html(&v["FormuleLegende"]),
        accessible_formula: html(&v["FormuleWAI"]),
        title: string(&v["titreFormule"]),
        window_title: string(&v["titreFenetre"]),
    }
}

pub(super) fn pillar(v: &Value) -> Pillar {
    Pillar {
        reference: reference(v),
        framework: optional(&v["palier"], reference),
        order: integer(choose(v, &["ordrePilier", "ordre", "P"])),
        framework_order: integer(&v["ordrePalier"]),
        language: flag(&v["estPilierLVE"]),
        common_core: flag(&v["estSocleCommun"]),
        service: optional(&v["Service"], reference),
        prefixes: string(&v["strPrefixes"]),
        level: optional(&v["niveauDAcquisition"], reference),
        used: flag(&v["utilise"]),
        editable: flag(&v["editable"]),
        score: number(&v["scoreEleve"]),
        score_hint: rich(&v["hintScoreEleve"]),
        jauge: data(&v["jaugeUnique"]),
    }
}

fn evaluation_level(v: &Value) -> EvaluationLevel {
    EvaluationLevel {
        reference: reference(v),
        abbreviation: string(&v["abbreviation"]),
        order: integer(&v["ordre"]),
        coefficient: number(&v["coefficient"]),
        pillar: optional(&v["pilier"], pillar),
        domain: optional(&v["domaine"], reference),
        item: optional(&v["item"], reference),
    }
}

fn evaluation(v: &Value) -> Evaluation {
    let mut levels = rows(&v["listeNiveauxDAcquisitions"], evaluation_level);
    levels.sort_by_key(|level| level.order);
    Evaluation {
        reference: reference(v),
        subject: optional(&v["matiere"], subject),
        teacher: optional(&v["individu"], teacher),
        period: optional(&v["periode"], reference),
        date: date(&v["date"]),
        coefficient: number(&v["coefficient"]),
        description: rich(&v["descriptif"]),
        themes: rows(&v["ListeThemes"], theme),
        frameworks: refs(&v["listePaliers"]),
        levels,
    }
}

fn appreciation(v: &Value) -> Appreciation {
    Appreciation {
        reference: reference(v),
        title: string(choose(v, &["Intitule", "intitule"])),
        text: rich(choose(v, &["appreciation", "commentaire", "L"])),
        closed: flag(&v["cloture"]),
    }
}

fn attendance_summary(v: &Value) -> AttendanceSummary {
    AttendanceSummary {
        absences: string(choose(v, &["strAbsences", "absences"])),
        delays: string(choose(v, &["strRetards", "retards"])),
        punishments: string(choose(v, &["strPunitions", "punitions"])),
        sanctions: string(choose(v, &["strSanctions", "sanctions"])),
    }
}

fn report_row(v: &Value, depth: usize) -> ReportRow {
    let children = if depth < 32 {
        rows(&v["ListeElements"], |row| report_row(row, depth + 1))
    } else {
        Vec::new()
    };
    ReportRow {
        reference: reference(v),
        subject: optional(&v["Matiere"], subject),
        teachers: rows(&v["ListeProfesseurs"], teacher),
        averages: averages(v),
        coefficient: grade_value(&v["Coefficient"]),
        appreciations: rows(&v["ListeAppreciations"], appreciation),
        curriculum: refs(&v["ElementsProgrammeBulletin"]),
        children,
        absence: attendance_summary(typed(&v["ListeAbsences"])),
        level: optional(&v["NiveauDAcquisition"], reference),
        group: optional(&v["SurMatiere"], reference),
        positioning: integer(&v["TypePositionnementClasse"]),
        group_order: integer(&v["OrdreRegroupement"]),
        row_order: integer(&v["OrdreDansRegroupement"]),
        colour: string(&v["couleur"]),
        display_flags: flags(v, |key| key.starts_with("Avec") || key == "A"),
        rounding: data(&v["Arrondi"]),
    }
}

/// Reads subject rows, student and class averages, and general comments.
pub fn report_card(v: &Value) -> ReportCard {
    let mut overall = averages(typed(&v["General"]));
    overall.default_scale = overall
        .default_scale
        .or_else(|| grade_value(&v["baremeParDefaut"]));
    let mut result = ReportCard {
        availability: ReportAvailability::Unknown,
        rows: rows(&v["ListeServices"], |row| report_row(row, 0)),
        summary_rows: rows(&v["ListeSurMatieres"], |row| report_row(row, 0)),
        overall,
        absence: attendance_summary(typed(&v["ListeAbsences"])),
        class: optional(&v["Classe"], group),
        student: optional(&v["eleve"], reference),
        comments: rows(
            &typed(&v["ObjetListeAppreciations"])["ListeAppreciations"],
            appreciation,
        ),
        comments_editable: boolean(&typed(&v["ObjetListeAppreciations"])["Editable"]),
        comment_count: integer(&v["nbAppreciationsRemplies"]),
        pillars: rows(&v["listePiliers"], pillar),
        mentions: refs(&v["listeMentions"]),
        mention_flags: rows(&v["listeMentions"], |row| {
            flags(row, |key| matches!(key, "imprimee" | "valorisante"))
        }),
        commitments: refs(&v["listeEngagements"]),
        certifications: refs(&v["ListeAttestations"]),
        student_certifications: refs(&v["listeAttestationsEleve"]),
        placements: refs(&v["ListeStages"]),
        orientation: refs(&typed(&v["Orientation"])["listeRubriques"]),
        pathways: refs(&typed(&v["ParcoursEducatif"])["listeParcours"]),
        pathway_kinds: refs(&typed(&v["ParcoursEducatif"])["listeGenreParcours"]),
        pathway_kind_allowed: rows(
            &typed(&v["ParcoursEducatif"])["listeGenreParcours"],
            |row| boolean(&row["autorise"]),
        ),
        annotations: data(&v["listeAnnotations"]),
        receipts: data(&v["listeAccusesReception"]),
        grade_scale: grade_value(&v["NoteBareme"]),
        publication_notice: string(&v["strInfoDatePublication"]),
        message: string(&v["Message"]),
        editable: flag(&v["Editable"]),
        graded_subjects: flag(&v["existeServiceAvecNotes"]),
        ungraded_subjects: flag(&v["existeServiceSansNotes"]),
        end_of_cycle_score: flag(&v["afficherScoreBilanFinDeCycle"]),
        positioning: integer(&v["TypePositionnementClasse"]),
        graph: string(&v["graphe"]),
        display: data(&v["ParametresAffichages"]),
    };
    let present = |grade: &Option<GradeValue>| {
        grade
            .as_ref()
            .is_some_and(|grade| grade.value != GradeMark::Empty)
    };
    if [&result.publication_notice, &result.message]
        .into_iter()
        .any(|message| message.as_ref().is_some_and(|s| !s.trim().is_empty()))
    {
        result.availability = ReportAvailability::Unavailable;
    } else if result.class.is_some()
        && (present(&result.overall.student)
            || result
                .comments
                .iter()
                .any(|comment| !comment.text.plain_text().trim().is_empty())
            || result
                .rows
                .iter()
                .chain(&result.summary_rows)
                .any(|row| published_report_row(row, &present)))
    {
        result.availability = ReportAvailability::Published;
    }
    result
}

fn published_report_row(row: &ReportRow, present: &impl Fn(&Option<GradeValue>) -> bool) -> bool {
    present(&row.averages.student)
        || row
            .appreciations
            .iter()
            .any(|comment| !comment.text.plain_text().trim().is_empty())
        || row
            .children
            .iter()
            .any(|row| published_report_row(row, present))
}

fn competency_count(v: &Value) -> CompetencyCount {
    CompetencyCount {
        level: reference(v),
        count: integer(&v["nbr"]),
    }
}

fn competency_row(v: &Value) -> CompetencyRow {
    CompetencyRow {
        reference: reference(v),
        service: named_reference(&v["service"]),
        service_label: html(&v["strServiceEtProf"]),
        colour: string(&v["couleur"]),
        competency: optional(&v["elementCompetence"], reference),
        competency_label: string(&v["strElmtCompetence"]),
        relations: refs(&v["relationsESI"]),
        levels: rows(&v["listeNiveaux"], competency_count),
        level_hint: plain(&v["hintNiveaux"]),
        position: optional(&v["posLSUNiveau"], reference),
        position_editable: flag(&v["posNiveauEditable"]),
        appreciation: rich(&v["appreciationA"]),
        appreciation_editable: flag(&v["appAEditable"]),
        printable: flag(&v["imprimable"]),
        grouped: flag(&v["estDansRegroupement"]),
    }
}

fn competency_column(v: &Value) -> CompetencyColumn {
    CompetencyColumn {
        reference: reference(v),
        hint: rich(&v["hint"]),
    }
}

/// Reads the competency report layout, assessed levels and comments.
pub fn competency_report(v: &Value) -> CompetencyReport {
    CompetencyReport {
        columns: rows(&v["listeColonnes"], competency_column),
        rows: rows(&v["listeLignes"], competency_row),
        report: report_card(v),
        layout: data(&v["maquette"]),
        class_positioning: integer(&v["positionnementClasse"]),
        ungraded_positioning: integer(&v["positionnementSansNote"]),
        group_comments: flag(&v["avecAppreciationsSurRegroupement"]),
    }
}

/// Reads details opened from a competency report row.
pub fn evaluation_details(v: &Value) -> EvaluationDetails {
    EvaluationDetails {
        title: string(&v["titreColonneEvaluation"]),
        rows: rows(&v["listeLignes"], competency_row),
    }
}

/// Reads assignments from a homework page or its home widget.
pub fn homework(v: &Value) -> Vec<Homework> {
    rows(choose(v, &["ListeTravauxAFaire", "listeTAF"]), assignment)
}

/// Retains the optional dedicated homework page controls alongside assignments.
pub fn homework_page(v: &Value) -> HomeworkPage {
    HomeworkPage {
        items: homework(v),
        digital_resources: data(&v["ListeRessourcesNumeriques"]),
        exams: data(&v["listeDS"]),
        subjects: data(&v["listeMatieres"]),
    }
}

/// Reads evaluations from an evaluation page or its home widget.
pub fn evaluations(v: &Value) -> Vec<Evaluation> {
    rows(&v["listeEvaluations"], evaluation)
}

/// Reads services from the shared grading selector.
pub fn services(v: &Value) -> Vec<SubjectAverage> {
    rows(choose(v, &["services", "listeServices"]), subject_average)
}

/// Reads appreciations from the shared report selector.
pub fn appreciations(v: &Value) -> Vec<Appreciation> {
    rows(
        choose(v, &["ListeAppreciations", "listeAppreciations"]),
        appreciation,
    )
}

/// Reads pillars from the shared competency selector.
pub fn pillars(v: &Value) -> Vec<Pillar> {
    rows(&v["listePiliers"], pillar)
}

/// Reads themes from the shared theme selector.
pub fn themes(v: &Value) -> Vec<Theme> {
    rows(choose(v, &["ListeThemes", "listeThemes"]), theme)
}
