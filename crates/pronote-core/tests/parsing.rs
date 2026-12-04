use chrono::{NaiveDate, NaiveTime};
use pronote_core::{
    model::GradeMark,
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
    assert_eq!(value.plain_text(), "Title\n5. First\n  - Nested\n6. Second\n> Quote\n> Second paragraph\nHeading\nA\tB\nC\n a\n  b \n");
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
    assert!(
        parse::homework(&json!({"ListeTravauxAFaire": {"_T": 24, "V": [null, 1, "wrong"]}}))
            .is_empty()
    );
    assert!(parse::timetable(&json!({"ListeCours": {"N": "wrong"}}))
        .lessons
        .is_empty());
}
