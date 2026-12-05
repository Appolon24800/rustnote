//! Types generated from `ui/app.slint` and the embedded interface symbols.

slint::include_modules!();

thread_local! {
    static ICONS: std::cell::RefCell<std::collections::HashMap<&'static [u8], slint::Image>> =
        std::cell::RefCell::default();
}

pub(crate) fn icon(name: &str) -> slint::Image {
    let svg: &'static [u8] = match name {
        "home" => include_bytes!("../../../../ui/icons/home.svg"),
        "calendar" => include_bytes!("../../../../ui/icons/calendar.svg"),
        "checklist" => include_bytes!("../../../../ui/icons/checklist.svg"),
        "grades" => include_bytes!("../../../../ui/icons/grades.svg"),
        "skills" => include_bytes!("../../../../ui/icons/skills.svg"),
        "report" => include_bytes!("../../../../ui/icons/report.svg"),
        "attendance" => include_bytes!("../../../../ui/icons/attendance.svg"),
        "message" => include_bytes!("../../../../ui/icons/message.svg"),
        "news" => include_bytes!("../../../../ui/icons/news.svg"),
        "food" => include_bytes!("../../../../ui/icons/food.svg"),
        "people" => include_bytes!("../../../../ui/icons/people.svg"),
        "person" => include_bytes!("../../../../ui/icons/person.svg"),
        "settings" => include_bytes!("../../../../ui/icons/settings.svg"),
        "left" => include_bytes!("../../../../ui/icons/left.svg"),
        "right" => include_bytes!("../../../../ui/icons/right.svg"),
        "back" => include_bytes!("../../../../ui/icons/back.svg"),
        "close" => include_bytes!("../../../../ui/icons/close.svg"),
        "check" => include_bytes!("../../../../ui/icons/check.svg"),
        "grid" => include_bytes!("../../../../ui/icons/grid.svg"),
        "list" => include_bytes!("../../../../ui/icons/list.svg"),
        "file" => include_bytes!("../../../../ui/icons/file.svg"),
        "refresh" => include_bytes!("../../../../ui/icons/refresh.svg"),
        "search" => include_bytes!("../../../../ui/icons/search.svg"),
        "qr" => include_bytes!("../../../../ui/icons/qr.svg"),
        "pin" => include_bytes!("../../../../ui/icons/pin.svg"),
        "link" => include_bytes!("../../../../ui/icons/link.svg"),
        "school" => include_bytes!("../../../../ui/icons/school.svg"),
        "edit" => include_bytes!("../../../../ui/icons/edit.svg"),
        "download" => include_bytes!("../../../../ui/icons/download.svg"),
        "copy" => include_bytes!("../../../../ui/icons/copy.svg"),
        "offline" => include_bytes!("../../../../ui/icons/offline.svg"),
        "alert" => include_bytes!("../../../../ui/icons/alert.svg"),
        "sun" => include_bytes!("../../../../ui/icons/sun.svg"),
        "language" => include_bytes!("../../../../ui/icons/language.svg"),
        "lock" => include_bytes!("../../../../ui/icons/lock.svg"),
        "info" => include_bytes!("../../../../ui/icons/info.svg"),
        "bell" => include_bytes!("../../../../ui/icons/bell.svg"),
        "bin" => include_bytes!("../../../../ui/icons/bin.svg"),
        "poll" => include_bytes!("../../../../ui/icons/poll.svg"),
        "send" => include_bytes!("../../../../ui/icons/send.svg"),
        "eye" => include_bytes!("../../../../ui/icons/eye.svg"),
        "leaf" => include_bytes!("../../../../ui/icons/leaf.svg"),
        _ => return slint::Image::default(),
    };
    ICONS.with(|icons| {
        icons
            .borrow_mut()
            .entry(svg)
            .or_insert_with(|| slint::Image::load_from_svg_data(svg).expect("embedded symbol"))
            .clone()
    })
}
