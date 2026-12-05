//! The provider table.
//!
//! One line per ENT: a stable id for saved accounts, a display name, the
//! page the login starts from, and the flow that performs it headlessly.
//! Addresses come from the open-source pronotepy client's ENT list and from
//! Index Éducation's own documentation of the connectors; they were not all
//! exercised against the live providers.

use super::{EntFlowSpec, EntProvider};

fn provider(id: &str, name: &str, url: &str) -> EntProvider {
    EntProvider {
        id: id.to_owned(),
        name: name.to_owned(),
        url: url.to_owned(),
    }
}

type Entry = (EntProvider, EntFlowSpec);

fn cas(id: &str, name: &str, url: &str) -> Entry {
    let flow = EntFlowSpec::Cas {
        url: url.to_owned(),
    };
    (provider(id, name, url), flow)
}

fn cas_educonnect(id: &str, name: &str, url: &str) -> Entry {
    let flow = EntFlowSpec::CasEduConnect {
        url: url.to_owned(),
    };
    (provider(id, name, url), flow)
}

fn open_ent_ng(id: &str, name: &str, url: &str) -> Entry {
    let flow = EntFlowSpec::OpenEntNg {
        url: url.to_owned(),
    };
    (provider(id, name, url), flow)
}

fn open_ent_ng_educonnect(id: &str, name: &str, domain: &str, provider_id: &str) -> Entry {
    let flow = EntFlowSpec::OpenEntNgEduConnect {
        domain: domain.to_owned(),
        provider_id: provider_id.to_owned(),
    };
    (provider(id, name, domain), flow)
}

/// Every provider, sorted by name.
pub(crate) fn table() -> Vec<Entry> {
    use EntFlowSpec::{HubEduConnect, SimpleAuth, Toutatice, Wayf};
    let mut entries = vec![
        (provider("atrium_sud", "Atrium Sud (PACA)", "https://www.atrium-sud.fr/connexion/login"), SimpleAuth { url: "https://www.atrium-sud.fr/connexion/login".to_owned(), form_attribute: Some(("id".to_owned(), "fm1".to_owned())) }),
        cas_educonnect("ac_orleans_tours", "ENT Orléans-Tours (NetOcentre)", "https://ent.netocentre.fr/cas/login?token=ce8ae867a0accc0b7577fcc340bb99f4&idpId=parentEleveEN-IdP"),
        cas_educonnect("ac_poitiers", "ENT Poitiers", "https://sp-ts.ac-poitiers.fr/dispatcher/index2.php"),
        cas_educonnect("ac_reunion", "ENT Réunion", "https://sso.ac-reunion.fr/saml/discovery/?idp_ident=https://educonnect.education.gouv.fr/idp"),
        cas("arsene76", "Arsène 76 (Seine-Maritime)", "https://cas.arsene76.fr/login?selection=ATS_parent_eleve"),
        cas_educonnect("arsene76_educonnect", "Arsène 76 (EduConnect)", "https://cas.arsene76.fr/login?selection=EDU_parent_eleve&service="),
        cas_educonnect("agora06", "Agora 06 (Alpes-Maritimes)", "https://cas.agora06.fr/login?selection=EDU&service="),
        cas_educonnect("cybercolleges42", "Cybercollèges 42 (Loire)", "https://cas.cybercolleges42.fr/login?selection=EDU_parent_eleve&service="),
        cas_educonnect("eclat_bfc", "ÉCLAT BFC (Bourgogne-Franche-Comté)", "https://cas.eclat-bfc.fr/login?selection=EDU&service="),
        cas_educonnect("ecollege_haute_garonne", "e-Collège Haute-Garonne (31)", "https://cas.ecollege.haute-garonne.fr/login?selection=EDU_parent_eleve&service="),
        cas("ent27", "ENT 27 (Eure en Normandie)", "https://cas.ent27.fr/login?selection=ATS_parent_eleve"),
        open_ent_ng("ent77", "ENT 77 Seine-et-Marne", "https://ent77.seine-et-marne.fr/auth/login"),
        open_ent_ng_educonnect("ent94", "ENT 94 Val-de-Marne", "https://ent94.opendigitaleducation.com", "urn:fi:ent:prod-cd94-edu:1.0"),
        cas_educonnect("ent_auvergnerhonealpes", "Ma classe Auvergne-Rhône-Alpes", "https://cas.ent.auvergnerhonealpes.fr/login?selection=EDU&service="),
        cas("ent_creuse", "ENT Creuse (23)", "https://cas.entcreuse.fr/login?selection=ATS_parent_eleve"),
        cas_educonnect("ent_creuse_educonnect", "ENT Creuse (EduConnect)", "https://cas.entcreuse.fr/login?selection=EDU"),
        open_ent_ng("ent_ecollege78", "e-Collège 78 Yvelines", "https://ent.ecollege78.fr/auth/login"),
        open_ent_ng_educonnect("ent_hdf", "ENT Hauts-de-France", "https://enthdf.fr", ""),
        open_ent_ng("ent_essonne", "Mon Collège Essonne (91)", "https://www.moncollege-ent.essonne.fr/auth/login"),
        open_ent_ng("ent_mayotte", "ENT Mayotte (Open Digital Education)", "https://mayotte.opendigitaleducation.com/auth/login"),
        open_ent_ng_educonnect("ent_var", "Mon Collège Var (83)", "https://moncollege-ent.var.fr", "urn:fi:ent:prod-cd83-edu:1.0"),
        (provider("ent_elyco", "e-lyco (Académie de Nantes)", "https://cas3.e-lyco.fr"), Wayf { domain: "https://cas3.e-lyco.fr".to_owned() }),
        // pronotepy names this flow "bordeaux", but it is Index Éducation's
        // hub EduConnect, not the Lycée Connecté portal.
        (provider("bordeaux", "ENT Bordeaux (Gironde, hub EduConnect)", "https://hubeduconnect.index-education.net/EduConnect/cas/login"), HubEduConnect),
        open_ent_ng("ile_de_france", "ENT Île-de-France", "https://ent.iledefrance.fr/auth/login"),
        cas_educonnect("laclasse_educonnect", "La Classe (Lyon)", "https://www.laclasse.com/sso/educonnect"),
        (provider("laclasse_lyon", "La Classe (Lyon), compte local", "https://www.laclasse.com/sso/login"), SimpleAuth { url: "https://www.laclasse.com/sso/login".to_owned(), form_attribute: None }),
        (provider("l_normandie", "L'Éduc de Normandie", "https://ent.l-educdenormandie.fr"), EntFlowSpec::OpenEntNgEduConnect { domain: "https://ent.l-educdenormandie.fr".to_owned(), provider_id: String::new() }),
        open_ent_ng("lyceeconnecte_aquitaine", "Lycée Connecté (Aquitaine)", "https://mon.lyceeconnecte.fr/auth/login"),
        open_ent_ng_educonnect("lyceeconnecte_edu", "Lycée Connecté (EduConnect)", "https://mon.lyceeconnecte.fr", ""),
        cas_educonnect("monbureaunumerique", "Mon Bureau Numérique (Nancy-Metz, Reims, Strasbourg)", "https://cas.monbureaunumerique.fr/login?selection=EDU&service="),
        cas_educonnect("occitanie_montpellier_educonnect", "Mon ENT Occitanie (Montpellier, EduConnect)", "https://cas.mon-ent-occitanie.fr/login?selection=MONT-EDU_parent_eleve&service="),
        cas("occitanie_montpellier", "Mon ENT Occitanie (Montpellier)", "https://cas.mon-ent-occitanie.fr/login?selection=CSES-ENT_parent_eleve"),
        cas_educonnect("occitanie_toulouse_edu", "Mon ENT Occitanie (Toulouse)", "https://cas.mon-ent-occitanie.fr/login?selection=TOULO-EDU_parent_eleve&service="),
        open_ent_ng("neoconnect_guadeloupe", "NéoConnect Guadeloupe", "https://neoconnect.opendigitaleducation.com/auth/login"),
        (provider("colleges_somme", "Collèges de la Somme (80)", "http://www.colleges.cg80.fr/identification/identification.php"), SimpleAuth { url: "http://www.colleges.cg80.fr/identification/identification.php".to_owned(), form_attribute: None }),
        cas("kosmos", "Kosmos Éducation (Lycée Jean Renoir Munich)", "https://cas.kosmoseducation.com/login"),
        open_ent_ng("paris_classe_numerique", "Paris Classe Numérique", "https://ent.parisclassenumerique.fr/auth/login"),
        cas_educonnect("seinesaintdenis_edu", "Webcollège Seine-Saint-Denis (93)", "https://cas.webcollege.seinesaintdenis.fr/login?selection=EDU_parent_eleve&service="),
        (provider("toutatice", "Toutatice (Académie de Rennes)", "https://www.toutatice.fr/portail/auth/MonEspace"), Toutatice),
        cas_educonnect("val_de_marne", "Mon Collège Val-de-Marne (94)", "https://cas.moncollege.valdemarne.fr/login?selection=EDU_parent_eleve"),
        cas("val_doise", "Mon Collège Val-d'Oise (95)", "https://cas.moncollege.valdoise.fr/login?selection=eleveparent"),
        // The provider whose flow only runs in a browser so far.
        (provider("enc_hauts_de_seine", "ENC Hauts-de-Seine (92)", "https://enc.hauts-de-seine.fr/"), EntFlowSpec::Browser),
    ];
    entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    entries
}
