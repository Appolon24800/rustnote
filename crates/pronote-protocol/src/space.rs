//! PRONOTE spaces and their entry pages.
//!
//! An instance serves one page per space. Mobile pages carry a `mobile.` prefix
//! and their own espace number. The official mobile app only uses mobile pages.

use std::fmt;

/// A PRONOTE user space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Space {
    Direction,
    Professor,
    /// Vie scolaire.
    SchoolLife,
    Parent,
    Student,
    Accompanying,
    Company,
}

impl Space {
    pub const ALL: [Space; 7] = [
        Space::Direction,
        Space::Professor,
        Space::SchoolLife,
        Space::Parent,
        Space::Student,
        Space::Accompanying,
        Space::Company,
    ];

    const MOBILE_PAGES: [&'static str; 7] = [
        "mobile.direction.html",
        "mobile.professeur.html",
        "mobile.viescolaire.html",
        "mobile.parent.html",
        "mobile.eleve.html",
        "mobile.accompagnant.html",
        "mobile.entreprise.html",
    ];

    const DESKTOP_PAGES: [&'static str; 7] = [
        "direction.html",
        "professeur.html",
        "viescolaire.html",
        "parent.html",
        "eleve.html",
        "accompagnant.html",
        "entreprise.html",
    ];

    fn index(self) -> usize {
        Space::ALL.iter().position(|s| *s == self).unwrap_or(4)
    }

    /// Page name as served by the instance, for example `mobile.eleve.html`.
    pub fn page(self, mobile: bool) -> &'static str {
        let pages = if mobile {
            &Space::MOBILE_PAGES
        } else {
            &Space::DESKTOP_PAGES
        };
        pages[self.index()]
    }

    /// Espace number (`a`) of the mobile page, as listed by an instance's
    /// `InfoMobileApp.json`. Observed on the demonstration instance,
    /// 2026-12-04.
    pub fn mobile_genre(self) -> i64 {
        match self {
            Space::Direction => 17,
            Space::Professor => 8,
            Space::SchoolLife => 14,
            Space::Parent => 7,
            Space::Student => 6,
            Space::Accompanying => 26,
            Space::Company => 39,
        }
    }

    /// Wire number of a supported mobile or desktop space.
    pub(crate) fn genre(self, mobile: bool) -> i64 {
        if mobile {
            return self.mobile_genre();
        }
        match self {
            Space::Direction => 16,
            Space::Professor => 1,
            Space::SchoolLife => 13,
            Space::Parent => 2,
            Space::Student => 3,
            Space::Accompanying => 25,
            Space::Company => 4,
        }
    }

    /// Guesses the space from a page name such as `mobile.parent.html`.
    pub fn from_page(page: &str) -> Option<Space> {
        Space::ALL
            .into_iter()
            .find(|s| s.page(true) == page || s.page(false) == page)
    }
}

impl fmt::Display for Space {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.page(false).trim_end_matches(".html"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages() {
        assert_eq!(Space::Student.page(true), "mobile.eleve.html");
        assert_eq!(Space::Parent.page(false), "parent.html");
        assert_eq!(Space::from_page("mobile.parent.html"), Some(Space::Parent));
        assert_eq!(Space::Student.mobile_genre(), 6);
        assert_eq!(Space::Parent.genre(false), 2);
        assert_eq!(Space::Professor.genre(false), 1);
    }
}
