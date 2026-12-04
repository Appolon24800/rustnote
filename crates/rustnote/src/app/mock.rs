//! Deterministic fixtures for a fictional lycée and a short simulated connection.

use std::time::Duration;

use chrono::{Days, NaiveDate, NaiveDateTime};

use super::{model::*, provider::*};

/// A school day within the two populated weeks.
pub fn today() -> NaiveDate {
    date(2026, 12, 3)
}

/// The clock used to position the timetable marker and compute fixture age.
pub fn now() -> NaiveDateTime {
    at(today(), 10, 28)
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

fn at(day: NaiveDate, hour: u32, minute: u32) -> NaiveDateTime {
    day.and_hms_opt(hour, minute, 0).expect("fixture time")
}

fn offset(day: NaiveDate, days: i64) -> NaiveDate {
    if days < 0 {
        day - Days::new(days.unsigned_abs())
    } else {
        day + Days::new(days.unsigned_abs())
    }
}

const SUBJECTS: [(&str, &str, &str, u32); 9] = [
    ("Mathématiques", "Maths", "Mme Besson", 0x5979DC),
    ("Français", "Français", "M. Moreau", 0x995DB1),
    ("Histoire-géographie", "Histoire", "Mme Le Goff", 0xB06A35),
    ("Anglais", "Anglais", "Mme Wilson", 0x397E69),
    ("Physique-chimie", "Physique", "M. Caron", 0x587C9B),
    (
        "Sciences de la vie et de la Terre",
        "SVT",
        "Mme Delaunay",
        0x548047,
    ),
    ("Espagnol", "Espagnol", "Mme Ortega", 0xC36367),
    (
        "Éducation physique et sportive",
        "EPS",
        "M. Diallo",
        0x307D89,
    ),
    ("Sciences numériques", "SNT", "M. Faure", 0x6C6DA8),
];

fn subject(index: usize) -> Subject {
    let (name, short_name, _, color) = SUBJECTS[index];
    Subject {
        id: format!("s{index}"),
        name: name.into(),
        short_name: short_name.into(),
        color,
    }
}

fn attachment(name: &str, path: &str) -> Attachment {
    Attachment {
        name: name.into(),
        url: format!("https://jean-moulin.example/{path}"),
    }
}

fn student() -> Student {
    Student {
        id: "lea".into(),
        name: "Léa Martin".into(),
        class_name: "2nde 3".into(),
        birthday: date(2011, 4, 17),
        email: "lea.martin@example.org".into(),
        address: "18 rue des Tilleuls\n69003 Lyon".into(),
        ical_url: "https://jean-moulin.example/calendrier/lea.ics".into(),
    }
}

fn account(parent: bool) -> ClientInfo {
    let mut children = vec![student()];
    if parent {
        children.push(Student {
            id: "nina".into(),
            name: "Nina Martin".into(),
            class_name: "2nde 1".into(),
            email: "nina.martin@example.org".into(),
            ical_url: "https://jean-moulin.example/calendrier/nina.ics".into(),
            ..student()
        });
    }
    ClientInfo {
        id: if parent { "parent" } else { "student" }.into(),
        name: if parent {
            "Camille Martin"
        } else {
            "Léa Martin"
        }
        .into(),
        establishment: "Lycée Jean Moulin".into(),
        login: None,
        parent,
        children,
    }
}

fn timetable() -> Vec<Lesson> {
    let start = offset(today(), -3);
    let schedules = [
        [0, 3, 5, 1, 8],
        [2, 1, 4, 7, 6],
        [3, 5, 0, 8, 2],
        [0, 1, 4, 3, 7],
        [6, 2, 8, 1, 5],
    ];
    let content = [
        "Fonctions affines. Lecture graphique, tableau de valeurs et tracé dans un repère.",
        "Étude de la scène d'exposition. Identifier les personnages et les enjeux du dialogue.",
        "Les villes au Moyen Âge. Analyse croisée du plan de Lyon et d'un récit de voyage.",
        "Prepare a short presentation about a neighbourhood you know well.",
        "Mesure de la masse volumique de trois matériaux au laboratoire.",
        "Observer et décrire la biodiversité à l'échelle d'un écosystème.",
        "Presentar a una persona con el vocabulario de la familia.",
        "Badminton, déplacements et construction du point.",
        "Les données structurées. Trier et filtrer un tableau à partir d'un fichier CSV.",
    ];
    let mut lessons = Vec::new();
    for week in 0..2 {
        for (day, schedule) in schedules.iter().enumerate() {
            for (slot, &index) in schedule.iter().enumerate() {
                if day == 2 && slot > 2 || (day + week) % 4 == 1 && slot == 1 {
                    continue;
                }
                let date = offset(start, (week * 7 + day) as i64);
                let (hour, minute) = [(8, 15), (10, 15), (11, 15), (13, 30), (15, 30)][slot];
                let starts = at(date, hour, minute);
                lessons.push(Lesson {
                    id: format!("l{week}-{day}-{slot}"),
                    subject: subject(index),
                    starts,
                    ends: starts + chrono::Duration::minutes(55),
                    teacher: SUBJECTS[index].2.into(),
                    room: if week == 0 && day == 3 && slot == 2 {
                        "Labo 2".into()
                    } else {
                        [
                            "B204", "A112", "B108", "A105", "Labo 1", "Labo 3", "A206", "Gymnase",
                            "C102",
                        ][index]
                            .into()
                    },
                    group: "2nde 3".into(),
                    status: match (week, day, slot) {
                        (0, 3, 2) => LessonStatus::Modified,
                        (0, 3, 3) | (1, 1, 3) => LessonStatus::Cancelled,
                        _ => LessonStatus::Scheduled,
                    },
                    content: content[index].into(),
                    attachments: if index == 0 || index == 1 {
                        vec![attachment(
                            "Support de cours.pdf",
                            &format!("documents/lesson-{week}-{day}-{slot}.pdf"),
                        )]
                    } else {
                        vec![]
                    },
                });
            }
        }
    }
    lessons
}

fn homework() -> Vec<Homework> {
    let records = [
        (2, -2, "Carte des échanges en Méditerranée", "Compléter la légende de la carte. Utiliser les trois figurés vus en classe.", false),
        (0, 0, "Exercices sur les fonctions affines", "Faire les exercices 22 et 24 page 87. Tracer les deux droites dans le même repère et expliquer leur point d'intersection.", false),
        (3, 0, "A place that matters to me", "Write 100 words about a place you know. Use at least five adjectives and bring your draft to class.", false),
        (5, 0, "Schéma de la cellule végétale", "Ajouter les légendes au schéma et indiquer le rôle du noyau.", true),
        (1, 1, "Lire l'acte II de L'Avare", "Relever deux répliques d'Harpagon qui montrent sa méfiance. Apporter le livre en classe.", false),
        (4, 1, "Préparer le compte rendu du TP", "Reporter les mesures dans un tableau. Donner chaque résultat avec son unité.", false),
        (6, 4, "Mi familia", "Préparer une présentation orale d'une minute sur les membres de la famille.", false),
        (8, 4, "Nettoyer le tableau CSV", "Supprimer les doublons et uniformiser le format des dates dans le tableau.", true),
        (2, 5, "Lyon au Moyen Âge", "Lire les documents 2 à 4 et répondre aux questions dans le cahier.", false),
        (7, 5, "Règles du badminton", "Relire les règles du service et préparer une question sur l'arbitrage.", false),
        (0, 6, "Problème de proportionnalité", "Présenter deux méthodes de résolution pour la question 3.", false),
        (1, 7, "Préparer la lecture à voix haute", "Enregistrer une minute de lecture en respectant les pauses du texte.", false),
    ];
    records
        .iter()
        .enumerate()
        .map(|(i, &(s, day, title, description, done))| Homework {
            id: format!("h{i}"),
            subject: subject(s),
            due: offset(today(), day),
            title: title.into(),
            description: description.into(),
            done,
            attachments: if i % 3 == 1 {
                vec![attachment(
                    "Consignes.pdf",
                    &format!("documents/homework-{i}.pdf"),
                )]
            } else {
                vec![]
            },
        })
        .collect()
}

fn periods() -> Vec<Period> {
    [
        (date(2026, 9, 1), date(2026, 11, 27), "term-one"),
        (date(2026, 11, 30), date(2027, 3, 12), "term-two"),
        (date(2027, 3, 15), date(2027, 6, 25), "term-three"),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (starts, ends, key))| Period {
        id: format!("p{index}"),
        starts,
        ends,
        name_key: key.into(),
    })
    .collect()
}

fn average(student: f32, delta: f32) -> Average {
    Average {
        student,
        class: student - 1.7,
        min: student - 6.4,
        max: 19.8,
        change: delta,
    }
}

fn grades() -> Vec<Grades> {
    let titles = [
        "Fonctions affines",
        "Lecture analytique",
        "Les villes médiévales",
        "Oral presentation",
        "Masse volumique",
        "Biodiversité locale",
        "Expresión oral",
        "Cycle badminton",
        "Données structurées",
    ];
    let comments = [
        "Raisonnement clair. Pense à détailler la dernière étape.",
        "Des exemples bien choisis. Appuie chaque idée sur une citation.",
        "Bonne lecture des documents. Soigne la légende de ta carte.",
        "Clear ideas and good pronunciation. Try linking your examples.",
        "Les mesures sont justes. N'oublie pas les unités sur le graphique.",
        "Observations précises et vocabulaire bien utilisé.",
        "Muy buen vocabulario. Revisa la concordancia de los adjetivos.",
        "De bons déplacements et une progression au service.",
        "Tableau bien organisé. Explique comment tu as traité les doublons.",
    ];
    let starts = [date(2026, 11, 19), date(2026, 12, 3), date(2027, 6, 21)];
    (0..3)
        .map(|term| {
            let subjects: Vec<_> = (0..9)
                .map(|s| {
                    let score = [16.5, 15.0, 14.5, 17.0, 14.0, 15.5, 16.0, 15.0, 16.5][s]
                        + (term as f32 - 1.0) * 0.6;
                    SubjectGrades {
                        subject: subject(s),
                        average: average(score, [1.2, 0.5, -0.3][s % 3]),
                        coefficient: if s == 0 || s == 1 { 2.0 } else { 1.0 },
                        grades: [0.0, -0.8, 0.4, -1.5]
                            .into_iter()
                            .enumerate()
                            .map(|(i, delta)| Grade {
                                id: format!("g{term}-{s}-{i}"),
                                date: if term == 1 {
                                    offset(starts[term], -(((s + i) % 4) as i64))
                                } else {
                                    offset(starts[term], -((s + i * 7) as i64))
                                },
                                title: if i == 0 {
                                    titles[s].into()
                                } else {
                                    format!("{} · {}", titles[s], 4 - i)
                                },
                                score: score + delta,
                                out_of: 20.0,
                                class_average: score - 1.6,
                                min: score - 6.5,
                                max: 19.5,
                                coefficient: if i == 0 { 2.0 } else { 1.0 },
                                comment: comments[s].into(),
                            })
                            .collect(),
                    }
                })
                .collect();
            let weighted = subjects
                .iter()
                .map(|s| s.average.student * s.coefficient)
                .sum::<f32>()
                / subjects.iter().map(|s| s.coefficient).sum::<f32>();
            Grades {
                period_id: format!("p{term}"),
                average: average(weighted, if term == 0 { 0.0 } else { 0.6 }),
                subjects,
            }
        })
        .collect()
}

fn evaluations() -> Vec<Evaluation> {
    let areas = [
        [
            "Modéliser une situation",
            "Justifier un raisonnement",
            "Lire un graphique",
            "Calculer avec des fractions",
        ],
        [
            "Analyser un texte",
            "Structurer un paragraphe",
            "Lire à voix haute",
            "Employer le vocabulaire littéraire",
        ],
        [
            "Situer un événement",
            "Comparer des documents",
            "Construire une légende",
            "Expliquer une notion",
        ],
        [
            "Comprendre un dialogue",
            "Interagir à l'oral",
            "Rédiger un récit",
            "Employer les temps du passé",
        ],
    ];
    let period_list = periods();
    let mut records = Vec::new();
    for (period, range) in period_list.iter().enumerate() {
        for (index, skills) in areas.iter().enumerate() {
            for (skill, title) in skills.iter().enumerate() {
                records.push(Evaluation {
                    id: format!("e{period}-{index}-{skill}"), period_id: range.id.clone(),
                    subject: subject(index), title: (*title).into(),
                    date: offset(range.starts, skill as i64),
                    teacher: SUBJECTS[index].2.into(), description: "Évaluation individuelle en classe à partir d'un document distribué.".into(),
                    level: [Level::Advanced, Level::Satisfactory, Level::Developing, Level::Insufficient][(skill + index + period) % 4],
                });
            }
        }
    }
    records
}

fn reports() -> Vec<Report> {
    grades().into_iter().enumerate().map(|(i, marks)| Report {
        period_id: marks.period_id, published: (i == 0).then(|| date(2026, 11, 30)),
        subjects: marks.subjects.into_iter().enumerate().map(|(s, marks)| ReportSubject {
            subject: marks.subject, teacher: SUBJECTS[s].2.into(), average: marks.average,
            absent_hours: if s == 0 || s == 4 { 1 } else { 0 },
            comment: marks.grades[0].comment.clone(),
        }).collect(),
        comment: "Un trimestre solide. Léa participe avec sérieux et gagne en autonomie. Poursuivez les efforts à l'oral.".into(),
        document: (i == 0).then(|| attachment("Bulletin du premier trimestre.pdf", "documents/bulletin-t1.pdf")),
    }).collect()
}

fn attendance() -> Attendance {
    Attendance {
        absences: [
            (11, 25, "Rendez-vous médical", true),
            (11, 17, "Motif en attente", false),
            (10, 13, "Maladie", true),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (month, day, reason, justified))| {
            let day = date(2026, month, day);
            Absence {
                id: format!("a{i}"),
                starts: at(day, 8, 15),
                ends: at(day, 10, 10),
                reason: reason.into(),
                justified,
            }
        })
        .collect(),
        delays: [
            (12, 1, 7, "Bus retardé", true),
            (11, 18, 12, "Arrivée après la sonnerie", false),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (month, day, minutes, reason, justified))| Delay {
            id: format!("d{i}"),
            at: at(date(2026, month, day), 8, 15 + minutes),
            minutes,
            reason: reason.into(),
            justified,
        })
        .collect(),
        punishments: [
            (
                11,
                12,
                "Retenue",
                "Devoir non rendu",
                "Refaire les exercices de la page 42.",
            ),
            (
                10,
                6,
                "Travail supplémentaire",
                "Matériel oublié",
                "Préparer la fiche de révision.",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (month, day, name, reason, assignment))| Punishment {
            id: format!("p{i}"),
            at: at(date(2026, month, day), 16, 0),
            name: name.into(),
            reason: reason.into(),
            given_by: "M. Caron".into(),
            duration_minutes: 60,
            assignment: assignment.into(),
        })
        .collect(),
    }
}

fn discussions() -> Vec<Discussion> {
    let threads = [
        (
            "Préparation du conseil de classe",
            "Mme Besson",
            2,
            [
                "Bonjour Léa, peux-tu me transmettre les remarques de la classe avant vendredi ?",
                "Bonjour Madame, je recueille les dernières réponses pendant la pause de midi.",
                "Merci Léa. Tu trouveras la fiche de synthèse en pièce jointe.",
            ],
        ),
        (
            "Sortie au musée des Confluences",
            "Mme Le Goff",
            1,
            [
                "Bonjour, pensez à faire signer l'autorisation pour la sortie du 15 décembre.",
                "Bonjour Madame, à quelle heure rentrons-nous au lycée ?",
                "Le retour est prévu à 16 h 30 devant le portail principal.",
            ],
        ),
        (
            "Compte rendu de physique",
            "M. Caron",
            0,
            [
                "Bonjour Léa, j'ai ajouté mes remarques sur ton compte rendu.",
                "Merci Monsieur, je corrigerai les unités sur le tableau.",
                "Tu peux déposer la version corrigée vendredi matin.",
            ],
        ),
        (
            "Atelier journal du lycée",
            "Mme Perrin",
            0,
            [
                "Bonjour Léa, souhaites-tu écrire un article pour le numéro de décembre ?",
                "Je prépare un article sur le club de lecture avec Nina.",
                "Parfait, rendez-vous au CDI jeudi à 12 h 45.",
            ],
        ),
    ];
    threads
        .into_iter()
        .enumerate()
        .map(|(i, (title, sender, unread, bodies))| Discussion {
            id: format!("thread-{i}"),
            subject: title.into(),
            correspondent: sender.into(),
            unread,
            closed: false,
            messages: bodies
                .into_iter()
                .enumerate()
                .map(|(j, body)| Message {
                    id: format!("message-{i}-{j}"),
                    author: if j == 1 { "Léa Martin" } else { sender }.into(),
                    outgoing: j == 1,
                    sent_at: at(
                        offset(today(), -(i as i64)),
                        8 + j as u32,
                        5 + j as u32 * 10,
                    ),
                    body: body.into(),
                    attachments: if i == 0 && j == 2 {
                        vec![attachment("Fiche de synthèse.pdf", "documents/conseil.pdf")]
                    } else {
                        vec![]
                    },
                })
                .collect(),
        })
        .collect()
}

fn information() -> Vec<Information> {
    let announcements = [
        ("Choisissez le prochain atelier", "category-school", "Les ateliers du mercredi reprennent en janvier. Votez pour l'activité que vous aimeriez retrouver.", "Le foyer accueillera le prochain cycle d'ateliers de 13 h 30 à 15 h. Le vote est ouvert jusqu'au 11 décembre."),
        ("Collecte solidaire de décembre", "category-school", "Le conseil de la vie lycéenne organise une collecte de produits d'hygiène.", "Déposez vos dons dans le hall avant le 16 décembre. Les bénévoles de l'association passeront au lycée le lendemain."),
        ("Rencontres parents-professeurs", "category-administration", "Les rendez-vous de seconde auront lieu le jeudi 17 décembre.", "L'accueil des familles commence à 16 h 30. Le plan des salles sera disponible dans le hall."),
        ("Des nouveautés au CDI", "category-culture", "Une sélection de bandes dessinées et de romans vient d'arriver.", "Venez découvrir la table au fond du CDI. Les emprunts avant les vacances peuvent être prolongés jusqu'au 11 janvier."),
        ("Match amical mercredi", "category-school", "L'association sportive invite les secondes à un tournoi de badminton.", "Les inscriptions sont ouvertes au gymnase. Prévoyez des chaussures d'intérieur et une gourde."),
        ("Horaires avant les vacances", "category-administration", "Le lycée fermera le vendredi 18 décembre à 17 h 30.", "Les cours reprendront le lundi 4 janvier. La permanence administrative sera fermée pendant les vacances."),
    ];
    announcements
        .into_iter()
        .enumerate()
        .map(|(i, (title, category, summary, paragraph))| Information {
            id: format!("news-{i}"),
            title: title.into(),
            author: if category == "category-culture" {
                "Centre de documentation"
            } else {
                "Lycée Jean Moulin"
            }
            .into(),
            published: offset(today(), -(i as i64) * 2),
            category_key: category.into(),
            read: i > 1,
            summary: summary.into(),
            paragraphs: vec![paragraph.into()],
            attachments: if i == 2 {
                vec![attachment("Plan du lycée.pdf", "documents/plan.pdf")]
            } else {
                vec![]
            },
            survey: (i == 0).then(|| Survey {
                question: "Quel atelier aimeriez-vous suivre ?".into(),
                options: ["Photographie", "Théâtre", "Échecs"]
                    .map(str::to_owned)
                    .to_vec(),
                response: None,
            }),
        })
        .collect()
}

fn menus() -> Vec<Menu> {
    [
        (
            "Salade de carottes",
            "Poulet rôti au thym",
            "Pommes de terre grenaille",
            "Poire",
        ),
        (
            "Velouté de courge",
            "Lasagnes aux légumes",
            "Salade verte",
            "Yaourt fermier",
        ),
        (
            "Betteraves vinaigrette",
            "Colin sauce citron",
            "Riz pilaf et brocolis",
            "Compote de pommes",
        ),
        (
            "Salade de lentilles",
            "Curry de pois chiches",
            "Riz basmati",
            "Tarte aux pommes",
        ),
        (
            "Concombre au fromage blanc",
            "Bœuf mijoté",
            "Purée de patates douces",
            "Clémentine",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(day, (starter, main, side, dessert))| Menu {
        date: offset(today(), day as i64 - 3),
        starter: starter.into(),
        main: main.into(),
        side: side.into(),
        dessert: dessert.into(),
        vegetarian: day == 1 || day == 3,
    })
    .collect()
}

fn teachers() -> Vec<TeachingStaff> {
    SUBJECTS
        .iter()
        .enumerate()
        .map(|(i, (_, _, name, _))| TeachingStaff {
            id: format!("t{i}"),
            name: (*name).into(),
            subjects: vec![subject(i)],
            can_message: true,
            head_teacher: i == 0,
        })
        .collect()
}

fn establishments() -> Vec<Establishment> {
    [
        ("Lycée Jean Moulin", "Lyon 3e", 0.8, "jean-moulin"),
        ("Lycée Rosa Parks", "Lyon 7e", 2.4, "rosa-parks"),
        ("Lycée Louise Michel", "Villeurbanne", 3.7, "louise-michel"),
    ]
    .into_iter()
    .map(|(name, town, distance_km, host)| Establishment {
        name: name.into(),
        town: town.into(),
        distance_km,
        url: format!("https://{host}.example/pronote/"),
    })
    .collect()
}

/// Mock connection condition used in the preview and via RUSTNOTE_MOCK.
#[derive(Clone, Copy, Default)]
pub enum MockCondition {
    #[default]
    Connected,
    Stale,
    Failed,
}

/// Supplies fictional records with the same asynchronous path as a live provider.
#[derive(Default)]
pub struct MockProvider(pub MockCondition);

impl MockProvider {
    fn read<T: Send + 'static>(&self, fixture: fn() -> T) -> Request<'static, T> {
        let condition = self.0;
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(220)).await;
            let freshness = match condition {
                MockCondition::Connected => Freshness::Fresh,
                MockCondition::Stale => Freshness::Stale {
                    fetched_at: now() - chrono::Duration::minutes(42),
                },
                MockCondition::Failed => return Err(ProviderError::Unavailable),
            };
            Ok(Resource {
                data: fixture(),
                freshness,
            })
        })
    }
}

impl DataProvider for MockProvider {
    fn accounts(&self) -> Request<'_, Vec<ClientInfo>> {
        self.read(|| vec![account(false), account(true)])
    }
    fn timetable(&self) -> Request<'_, Vec<Lesson>> {
        self.read(timetable)
    }
    fn homework(&self) -> Request<'_, Vec<Homework>> {
        self.read(homework)
    }
    fn periods(&self) -> Request<'_, Vec<Period>> {
        self.read(periods)
    }
    fn grades(&self) -> Request<'_, Vec<Grades>> {
        self.read(grades)
    }
    fn evaluations(&self) -> Request<'_, Vec<Evaluation>> {
        self.read(evaluations)
    }
    fn reports(&self) -> Request<'_, Vec<Report>> {
        self.read(reports)
    }
    fn absences(&self) -> Request<'_, Vec<Absence>> {
        self.read(|| attendance().absences)
    }
    fn delays(&self) -> Request<'_, Vec<Delay>> {
        self.read(|| attendance().delays)
    }
    fn punishments(&self) -> Request<'_, Vec<Punishment>> {
        self.read(|| attendance().punishments)
    }
    fn discussions(&self) -> Request<'_, Vec<Discussion>> {
        self.read(discussions)
    }
    fn information(&self) -> Request<'_, Vec<Information>> {
        self.read(information)
    }
    fn menus(&self) -> Request<'_, Vec<Menu>> {
        self.read(menus)
    }
    fn teachers(&self) -> Request<'_, Vec<TeachingStaff>> {
        self.read(teachers)
    }
    fn establishments(&self) -> Request<'_, Vec<Establishment>> {
        self.read(establishments)
    }

    fn connect(&self, credentials: Credentials) -> Request<'_, ClientInfo> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(420)).await;
            if credentials.address.contains("offline") || matches!(self.0, MockCondition::Failed) {
                return Err(ProviderError::Offline);
            }
            if credentials.address.contains("suspended") {
                return Err(ProviderError::Suspended);
            }
            if credentials.username.trim().is_empty() || credentials.password != "rustnote" {
                return Err(ProviderError::WrongCredentials);
            }
            let username = credentials.username.trim();
            let mut profile = account(credentials.parent);
            profile.id = format!(
                "{}/{}@{}",
                profile.id,
                username,
                credentials.address.trim_end_matches('/')
            );
            profile.login = Some(username.into());
            Ok(Resource {
                data: profile,
                freshness: Freshness::Fresh,
            })
        })
    }
}
