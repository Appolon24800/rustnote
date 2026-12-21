use chrono::{NaiveDate, NaiveTime};
use pronote_core::{
    model::{GradeLabel, GradeMark},
    parse,
    text::{Block, RichText},
};
use serde_json::{json, Value};

#[test]
fn accepts_all_observed_date_and_time_forms() {
    let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    assert_eq!(parse::date(&json!({"_T": 7, "V": "21/09/2026"})), Some(day));
    assert_eq!(parse::date(&json!("21/09/26")), Some(day));
    assert_eq!(
        parse::datetime(&json!("21/09/2026 9:05:04")),
        day.and_hms_opt(9, 5, 4)
    );
    assert_eq!(
        parse::datetime(&json!("21/09/2026 09:05")),
        day.and_hms_opt(9, 5, 0)
    );
    assert_eq!(
        parse::datetime(&json!("21/09/26 09h05")),
        day.and_hms_opt(9, 5, 0)
    );
    assert_eq!(
        parse::datetime(&json!("21/09/2026 09h05")),
        day.and_hms_opt(9, 5, 0)
    );
    assert_eq!(
        parse::time(&json!("08h30")),
        NaiveTime::from_hms_opt(8, 30, 0)
    );
    assert_eq!(
        parse::time(&json!("08:30:05")),
        NaiveTime::from_hms_opt(8, 30, 5)
    );
    assert_eq!(
        parse::time(&json!("08:30")),
        NaiveTime::from_hms_opt(8, 30, 0)
    );
    assert_eq!(parse::datetime(&json!("31/02/2026")), None);
    assert_eq!(parse::time(&json!("166h30")), None);
    assert_eq!(parse::date(&Value::Null), None);
}

#[test]
fn document_and_textbook_rows_keep_download_and_link_metadata() {
    let inbox = parse::document_inbox(&json!({
        "listeDocuments": {"_T": 24, "V": [{
            "N": "67#document",
            "L": "School document",
            "listePJ": {"_T": 24, "V": [{
                "N": "37#file",
                "G": 1,
                "L": "document.pdf",
                "nomFichier": "document.pdf",
                "estUnLienInterne": false
            }]}
        }]}
    }));
    assert_eq!(inbox.school.len(), 1);
    assert_eq!(inbox.school[0].attachments.len(), 1);
    assert_eq!(
        inbox.school[0].attachments[0].reference.label,
        "document.pdf"
    );

    let textbooks = parse::digital_textbooks(&json!({
        "kiosque": {"listeRessources": {"_T": 24, "V": [{
            "N": "126#book",
            "titre": "Mathematics",
            "url": "https://books.example.test/open",
            "avecLien": true
        }]}}
    }));
    assert_eq!(
        textbooks[0].link.as_deref(),
        Some("https://books.example.test/open")
    );
}

#[test]
fn forum_posts_keep_full_conversation_content_and_files() {
    let topics = parse::forum_topics(&json!({
        "listeSujets": [{"N": "topic", "titre": "Debate", "strAuteur": "Teacher"}]
    }));
    let conversation = parse::forum_conversation(
        &json!({
            "sujet": {"N": "topic", "titre": "Debate"},
            "listePosts": [{
                "N": "post",
                "strAuteur": "Teacher",
                "contenu": {"_T": 21, "V": "<p>Read this <strong>carefully</strong>.</p>"},
                "strDate": "21/09/2026 09:05",
                "estAuteur": true,
                "listePJ": [{"N": "37#file", "G": 1, "L": "handout.pdf"}]
            }],
            "before": true,
            "after": false
        }),
        topics.into_iter().next().unwrap(),
    );
    assert_eq!(conversation.posts.len(), 1);
    assert_eq!(
        conversation.posts[0].body.plain_text(),
        "Read this carefully."
    );
    assert!(conversation.posts[0].authored);
    assert!(conversation.before);
    assert_eq!(conversation.posts[0].attachments[0].reference.id, "37#file");
}

#[test]
fn preserves_numeric_and_special_grade_spelling() {
    let cases = [
        ("15,5", GradeMark::Number(15.5)),
        ("0", GradeMark::Number(0.0)),
        ("15.5", GradeMark::Number(15.5)),
        ("|1", GradeMark::Absent),
        ("|2", GradeMark::Exempt),
        ("|3", GradeMark::NotGraded),
        ("|4", GradeMark::Unfit),
        ("|5", GradeMark::NotReturned),
        ("|6", GradeMark::AbsentZero),
        ("|7", GradeMark::NotReturnedZero),
        ("|8", GradeMark::Congratulations),
        ("|19", GradeMark::Code(19)),
        ("", GradeMark::Empty),
        ("Abs.", GradeMark::Absent),
        ("Disp.", GradeMark::Exempt),
        ("Non noté", GradeMark::NotGraded),
        ("N.R.", GradeMark::NotReturned),
        ("sur 20", GradeMark::Other),
        ("NaN", GradeMark::Other),
    ];
    for (raw, expected) in cases {
        let grade = parse::grade_value(&json!({"_T": 10, "V": raw})).unwrap();
        assert_eq!(grade.raw, raw);
        assert_eq!(grade.value, expected);
    }
    assert_eq!(
        parse::grade_value(&json!(2)).unwrap().value,
        GradeMark::Number(2.0)
    );
    assert_eq!(parse::grade_value(&json!({"_T": 10, "V": null})), None);
}

#[test]
fn decodes_html_entities_and_inline_styles() {
    let value = parse::html(&json!({"_T": 27, "V": concat!(
        "<P>Hello&nbsp;&amp; <strong>B<em>I</em></strong><u>U</u><s>S</s>",
        "<FONT COLOR='#123456'>C</FONT><span style='color: red; font-weight: 700'>D</span>",
        "<a HREF='/details?a=1&amp;b=2'>Link</a><img SRC='photo.png' ALT='Photo &amp; text'>",
        "<BR>line &#233; &#x1F600;</P>"
    )}));
    let Block::Paragraph(runs) = &value.blocks[0] else {
        panic!("expected paragraph");
    };
    let run = |text| runs.iter().find(|run| run.text == text).unwrap();
    assert!(run("B").style.bold);
    assert!(run("I").style.bold && run("I").style.italic);
    assert!(run("U").style.underline);
    assert!(run("S").style.strikethrough);
    assert_eq!(run("C").style.colour.as_deref(), Some("#123456"));
    assert_eq!(run("D").style.colour.as_deref(), Some("red"));
    assert!(run("D").style.bold);
    assert_eq!(run("Link").link.as_deref(), Some("/details?a=1&b=2"));
    assert_eq!(run("Photo & text").image.as_deref(), Some("photo.png"));
    assert_eq!(
        value.plain_text(),
        "Hello\u{a0}& BIUSCDLinkPhoto & text\nline é 😀"
    );
}

#[test]
fn renders_headings_nested_lists_quotes_and_tables() {
    let value = RichText::from_html(concat!(
        "<H2>Title</H2><ol start=5><li>First<ul><li>Nested</ul><li>Second</ol>",
        "<blockquote><p>Quote</p><p>Second paragraph</p></blockquote>",
        "<table><thead><tr><th colspan=2>Heading</th></tr></thead>",
        "<tbody><tr><td>A</td><td rowspan=2>B</td></tr><tr><td>C</td></tr></tbody></table>",
        "<pre> a\n  b </pre><hr>"
    ));
    assert!(matches!(value.blocks[0], Block::Heading(2, _)));
    assert!(matches!(
        value.blocks[1],
        Block::List { start: Some(5), .. }
    ));
    assert!(matches!(value.blocks[2], Block::Quote(_)));
    let Block::Table(rows) = &value.blocks[3] else {
        panic!("expected table");
    };
    assert!(rows[0][0].header);
    assert_eq!(rows[0][0].columns, 2);
    assert_eq!(rows[1][1].rows, 2);
    assert_eq!(value.plain_text(), "Title\n5. First\n  - Nested\n6. Second\n> Quote\n> Second paragraph\nHeading\t\nA\tB\nC\t\n a\n  b \n");
}

#[test]
fn treats_unsafe_links_as_text_and_skips_active_elements() {
    let value =
        RichText::from_html("<script>ignore()</script><a href='JaVaScRiPt:alert(1)'>Hello</a>");
    let Block::Paragraph(runs) = &value.blocks[0] else {
        panic!("expected paragraph");
    };
    assert!(runs[0].link.is_none());
    assert_eq!(value.plain_text(), "Hello");
    assert_eq!(
        RichText::from_plain("2 < 3\n4 > 3").plain_text(),
        "2 < 3\n4 > 3"
    );
}

#[test]
fn missing_and_malformed_fields_do_not_produce_spurious_rows() {
    for value in [json!({}), json!(null), json!({"_T": 24, "V": null})] {
        assert!(parse::timetable(&value).lessons.is_empty());
        assert!(parse::lesson_log(&value).entries.is_empty());
        assert!(parse::homework(&value).is_empty());
        assert!(parse::grades(&value).assignments.is_empty());
        assert!(parse::evaluations(&value).is_empty());
        assert!(parse::report_card(&value).rows.is_empty());
        assert!(parse::competency_report(&value).rows.is_empty());
        assert!(parse::attendance(&value).events.is_empty());
        assert!(parse::news(&value).modes.is_empty());
        assert!(parse::discussions(&value).rows.is_empty());
        assert!(parse::messages(&value).items.is_empty());
        assert!(parse::menus(&value).days.is_empty());
        assert!(parse::teaching_staff(&value).is_empty());
        assert!(parse::notification_centre(&value).sections.is_empty());
        assert!(parse::home(&value).agenda.is_empty());
        assert!(parse::agenda(&value).items.is_empty());
        assert!(parse::appointments(&value).items.is_empty());
        assert!(parse::establishments(&value).is_empty());
    }
    assert!(parse::homework(
        &json!({"ListeTravauxAFaire": {"_T": 24, "V": [null, 1, "wrong", {}]}})
    )
    .is_empty());
    assert!(parse::timetable(&json!({"ListeCours": {"N": "wrong"}}))
        .lessons
        .is_empty());
}

#[test]
fn renders_plain_and_typed_fields_without_guessing_from_punctuation() {
    let literal = "A &amp; B\n<word> remains";
    let homework = parse::homework(&json!({"ListeTravauxAFaire": [
        {"N": "plain", "descriptif": literal, "duree": 18.5},
        {"N": "rich", "descriptif": {"_T": 21, "V": "<p>A &amp; B</p>"}, "avecMiseEnForme": false}
    ]}));
    assert_eq!(homework[0].description.plain_text(), literal);
    assert_eq!(homework[0].duration, Some(18.5));
    assert_eq!(homework[0].done, None);
    assert_eq!(homework[1].description.plain_text(), "A & B");
    let messages = parse::messages(&json!({"listeMessages": [
        {"N": "plain", "contenu": literal, "estHTML": false},
        {"N": "html", "contenu": "<p>A &amp; B</p>", "estHTML": true,
         "listeDocumentsJoints": [{"N": "file", "L": "Paper.pdf", "G": 1}]}
    ]}));
    assert_eq!(messages.items[0].body.plain_text(), literal);
    assert_eq!(messages.items[1].body.plain_text(), "A & B");
    assert_eq!(
        messages.items[1].attachments[0].reference.label,
        "Paper.pdf"
    );
}

#[test]
fn applies_slot_grid_only_when_the_lesson_has_no_explicit_end() {
    let mut timetable = parse::timetable(&json!({"ListeCours": [
        {"N": "grid", "DateDuCours": "21/09/2026 08:00:00", "place": 0, "duree": 2},
        {"N": "explicit", "DateDuCours": "22/09/2026 08:00:00", "DateDuCoursFin": "22/09/2026 08:55:00",
         "place": 3, "duree": 2, "listeVisios": {"_T": 24, "V": [{"libelleLien": "Meeting", "url": "https://school.invalid/meeting"}]}},
        {"N": "unknown", "DateDuCours": "23/09/2026 08:00:00", "place": 6, "duree": 7},
        {"N": "invalid", "DateDuCours": "24/09/2026 08:00:00", "place": -1, "duree": 1}
    ]}));
    let slots = parse::slot_boundaries(&json!({"General": {
        "ListeHeures": {"_T": 24, "V": [{"L": "08h00"}, {"L": "08h30"}, {"L": "09h00"}]},
        "ListeHeuresFin": {"_T": 24, "V": [{"L": "08h25"}, {"L": "08h50"}, {"L": "09h25"}]}
    }}));
    parse::apply_slot_boundaries(&mut timetable, slots, Some(3));
    let end = |index: usize| timetable.lessons[index].ends_at.map(|date| date.time());
    assert_eq!(end(0), NaiveTime::from_hms_opt(8, 50, 0));
    assert_eq!(end(1), NaiveTime::from_hms_opt(8, 55, 0));
    assert!(end(2).is_none());
    assert!(end(3).is_none());
    assert_eq!(
        timetable.lessons[1].meetings[0].label.as_deref(),
        Some("Meeting")
    );
    assert!(!timetable.lessons[1].online);
}

#[test]
fn overall_averages_require_two_nonempty_values() {
    let grades = parse::grades(&json!({"moyGenerale": "0", "moyGeneraleClasse": ""}));
    assert!(grades.overall.student_and_class().is_none());
    let grades = parse::grades(&json!({"moyGenerale": "0", "moyGeneraleClasse": "12"}));
    assert_eq!(grades.overall.student_and_class().unwrap().0.raw, "0");
}

#[test]
fn resolves_safe_images_and_links_and_preserves_image_only_content() {
    let mut content = RichText::from_html(concat!(
        "<p><br><img src=''></p><table><tr><td></td></tr></table>",
        "<p><img src='image.png'><img src='tel:123'><img src='//other.invalid/image.png'>",
        "<a href='mailto:test@example.invalid'>Message</a></p>",
        "<pre> A<script>ignore</script><br> B </pre>"
    ));
    content.resolve_urls(
        &url::Url::parse("https://school.invalid/pronote/mobile.eleve.html").unwrap(),
    );
    assert_eq!(content.blocks.len(), 2);
    let Block::Paragraph(runs) = &content.blocks[0] else {
        panic!("paragraph expected");
    };
    assert_eq!(
        runs[0].image.as_deref(),
        Some("https://school.invalid/pronote/image.png")
    );
    assert!(runs[1].image.is_none() && runs[2].image.is_none());
    assert_eq!(runs[3].link.as_deref(), Some("mailto:test@example.invalid"));
    assert_eq!(content.blocks[1], Block::Preformatted(" A\n B ".into()));
    assert_eq!(RichText::from_html("<img src='photo.png'>").blocks.len(), 1);
}
#[test]
fn shared_services_keep_class_group_and_child_services() {
    let rows = parse::services(&json!({"services": {"_T": 24, "V": [
        {},
        {"L": "Mathematics", "classe": {"L": "Year 8"}, "services": [
            {"N": "service", "L": "Geometry", "groupe": {"L": "Group 2"}}
        ]}
    ]}}));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].class.as_ref().unwrap().reference.label, "Year 8");
    let nested = &rows[0].services[0];
    assert_eq!(nested.subject.reference.id, "service");
    assert_eq!(
        nested.group_context.as_ref().unwrap().reference.label,
        "Group 2"
    );
}

#[test]
fn plain_table_keeps_caption_style_and_spanning_columns() {
    let text = RichText::from_html(concat!(
        "<table><caption>Caption</caption><thead style='color: red'>",
        "<tr><th colspan='3'>Heading</th></tr></thead>",
        "<tbody><tr><td rowspan='2'>A</td><td>B</td><td rowspan='2'>C</td></tr>",
        "<tr><td colspan='invalid'>D</td></tr></tbody></table>"
    ));
    assert_eq!(text.plain_text(), "Caption\nHeading\t\t\nA\tB\tC\n\tD\t");
    let Block::Table(rows) = &text.blocks[1] else {
        panic!("expected table");
    };
    let Block::Paragraph(runs) = &rows[0][0].blocks[0] else {
        panic!("expected heading text");
    };
    assert_eq!(runs[0].style.colour.as_deref(), Some("red"));
}

#[test]
fn empty_numeric_strings_parse_as_none_without_error() {
    let rows = parse::pillars(&json!({
        "listePiliers": [
            {"N": "p1", "scoreEleve": ""},
            {"N": "p2", "scoreEleve": "  "},
            {"N": "p3", "scoreEleve": "42"},
            {"N": "p4", "scoreEleve": "12,5"},
            {"N": "p5", "scoreEleve": 0.0}
        ]
    }));
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].score, None);
    assert_eq!(rows[1].score, None);
    assert_eq!(rows[2].score, Some(42.0));
    assert_eq!(rows[3].score, Some(12.5));
    assert_eq!(rows[4].score, Some(0.0));
}

#[test]
fn maps_grade_code_1_absent() {
    assert_eq!(parse::grade_label("|1"), GradeLabel::Key("grade-absent"));
    assert_eq!(
        parse::grade_value(&json!({"_T": 10, "V": "|1"}))
            .unwrap()
            .label(),
        GradeLabel::Key("grade-absent")
    );
}

#[test]
fn maps_grade_code_2_exempt() {
    assert_eq!(parse::grade_label("|2"), GradeLabel::Key("grade-excused"));
}

#[test]
fn maps_grade_code_3_not_graded() {
    assert_eq!(parse::grade_label("|3"), GradeLabel::Key("grade-ungraded"));
}

#[test]
fn maps_grade_code_4_unfit() {
    assert_eq!(parse::grade_label("|4"), GradeLabel::Key("grade-unfit"));
}

#[test]
fn maps_grade_code_5_not_returned() {
    assert_eq!(
        parse::grade_label("|5"),
        GradeLabel::Key("grade-not-returned")
    );
}

#[test]
fn maps_grade_code_6_absent_zero() {
    assert_eq!(
        parse::grade_label("|6"),
        GradeLabel::Key("grade-absent-zero")
    );
}

#[test]
fn maps_grade_code_7_not_returned_zero() {
    assert_eq!(
        parse::grade_label("|7"),
        GradeLabel::Key("grade-not-returned-zero")
    );
}

#[test]
fn maps_grade_code_8_congratulations() {
    assert_eq!(
        parse::grade_label("|8"),
        GradeLabel::Key("grade-congratulations")
    );
}

#[test]
fn maps_empty_and_numeric_grade_labels() {
    assert_eq!(parse::grade_label(""), GradeLabel::Key("grade-missing"));
    assert_eq!(parse::grade_label("   "), GradeLabel::Key("grade-missing"));
    assert_eq!(
        parse::grade_label(" 15,5 "),
        GradeLabel::Value("15,5".into())
    );
    assert_eq!(parse::grade_label("19"), GradeLabel::Value("19".into()));
    assert_eq!(parse::grade_label("|19"), GradeLabel::Value("|19".into()));
}

#[test]
fn names_a_quiz_assignment() {
    let homework = |extra: serde_json::Value| {
        let mut row =
            serde_json::json!({"N": "147#a", "descriptif": "Exercises", "TAFFait": false});
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        parse::homework(&serde_json::json!({"ListeTravauxAFaire": {"_T": 24, "V": [row]}}))
            .remove(0)
    };

    // The school takes no done state from the student for a quiz answered
    // in PRONOTE: the interface shows no switch for it.
    assert!(!homework(serde_json::json!({})).is_quiz);
    assert!(homework(serde_json::json!({"executionQCM": {"N": "105#q", "G": 0}})).is_quiz);
}
