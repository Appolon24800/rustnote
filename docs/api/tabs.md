# Tabs and accounts

## ParametresUtilisateur

Both mobile spaces call this immediately after authentication with no
`Signature` and no `data`. The client loads permissions and navigation
from the response. The parent chooses a child before fetching child data.
The account labels below use fixture replacements.

```json
{"ressource":{"L":"Fixture text","G":5,"N":"128#…","listeRessources":[{"L":"Fixture text","G":4,"N":"46#…"}]},"listeOnglets":[{"G":7},{"G":61,"Onglet":[{"G":89},{"G":88}]}]}
```

| Key | JSON type | Meaning |
| --- | --- | --- |
| `ressource` | object | The student or parent account. See the key map below. |
| `listeOnglets` | array | Ordered tab tree. A node has integer `G` and may have an `Onglet` array of child nodes. |
| `listeOngletsInvisibles`, `listeOngletsNotification` | arrays of integers | Invisible tabs and tabs with notification support. |
| `listeInformationsEtablissements` | typed list | School details such as `Coordonnees`, logo and contact lists. |
| `listeMotifsAbsences`, `listeMotifsRetards` | typed lists, parent fixture only | Reason choices for attendance forms. |
| `parametresUtilisateur` | object | User preferences with `version` and feature sections. |
| `autorisationsSession`, `autorisations` | objects | Session and account rights. Individual fields vary by space. |
| `infosDroitDeconnexion` | object | Connection-hour limits for notes, homework and messaging. |
| `autorisationKiosque` | boolean | Whether the account can use the resource kiosk. |
| `tabEtablissementsModeleGrille` | array | School-specific grids. Empty in both fixtures. |

### Resource keys

Here, student also includes the child objects in the parent response.
Observed values are non-null. Fields listed for one role can be absent
in the other role, and student-specific options vary by child.

| Key | JSON type | Role and meaning |
| --- | --- | --- |
| `L` | string | Both. Display label. |
| `N` | string | Both. Current-session resource reference. |
| `G` | integer | Both. `4` student, `5` parent. |
| `P` | integer | Student. Resource position. |
| `Etablissement` | typed object | Student. School reference with `L` and `N`. |
| `photoBase64` | typed object | Student. `_T:25,V:0` in the capture. |
| `avecPhoto` | boolean | Student. Photo exists. |
| `classeDEleve` | object | Student. Current class reference with `L` and `N`. |
| `estClasseRattachementduJour` | boolean | Student. Current class uses the attachment for this day. |
| `listeClassesHistoriques` | typed list | Student. Class references with `courant`, `AvecNote`, `AvecFiliere` booleans. |
| `listeGroupes` | typed list | Student. Group references. |
| `listeOngletsPourPeriodes` | typed list | Student. Per-tab periods. See below. |
| `listeOngletsPourPiliers` | typed list | Student. Per-tab competence frameworks. |
| `listeMatieresDeclarationDispense` | typed list | Parent's child. Subjects eligible for an exemption declaration. Empty in the fixture. |
| `passeLeBrevet` | boolean | Student. Brevet participation, absent for one demo child. |
| `listeNumerosUtiles` | typed list | Both account roots. Useful numbers. Empty in the fixtures. |
| `listeRessources` | array | Parent. Students selectable by the account. |
| `listeClassesDelegue` | typed list | Parent. Classes represented by this parent. |
| `estDelegue`, `estMembreCA` | booleans | Parent. Representative and board-member flags. |
| `avecDiscussionResponsables` | boolean | Parent. Communication with other parents. |
| `nbMaxJoursDeclarationAbsence` | integer | Parent. Day limit for absence declarations. |
| `nbMaxJoursDeclarationDispCD`, `nbMaxJoursDeclarationDispLD` | integers | Parent. Day limits for short and long exemptions. |

Each entry in `listeOngletsPourPeriodes.V` has `G` for the tab,
`listePeriodes` wrapping an array, and `periodeParDefaut` wrapping a
reference. A period record has `L` and `N` strings, `G` integer,
`A` boolean and `GenreNotation` integer. The demo has `G:2` and
`GenreNotation:1` for trimesters, and `G:4` and `GenreNotation:0`
for the out-of-period entry. An item in `listeOngletsPourPiliers.V`
has a tab number in `G` and a typed `listePaliers` array. The demo
framework objects carry `G`, `L`, `N` and `listePiliers`.

For the parent space, send
`"Signature":{"onglet":16,"membre":{"N":"46#…","G":4}}` for the chosen
child. The official client makes a child reference from the selected
element's `N` and `G`. Request data may also contain a child reference
under `ressource`, `Ressource`, `Eleve` or `eleve`, depending on the
function. These keys come from the request class. Switching children uses
the next child's reference on the same session. The fixtures for both parent
home pages confirm this. Each child has its own class and period metadata.
[Student fixture](../../fixtures/demo/ParametresUtilisateur_student.json) ·
[Parent fixture](../../fixtures/demo/ParametresUtilisateur_parent.json)

## Tab numbers

The enum `TypeGenreOngletInternet` defines the integers. The modules
`declarationongletspnmobileeleve.js` and
`declarationongletspnmobileparent.js` map the enabled leaves to pages.
Use the tree returned for the logged-in account. The same integer can
appear in engineering metadata without being selectable in the account.

| Demo group | Tab numbers and pages |
| --- | --- |
| Root | `7` home, `16` timetable. |
| `61` homework | `89` lesson log, `88` homework, `275` educational forum, `250` digital textbooks. |
| `5` school life | `37` staff, `19` attendance summary. |
| `3` grades | `198` recent grades, `12` grade report, `13` report card, `41` class council, `227` previous-year report cards. |
| `55` competencies | `201` recent evaluations, `100` competency report, `228` previous-year competency reports. |
| `52` internships | `288` search process, `42` end-of-internship record, `101` offers. |
| `2` school communication | `131` messaging, `8` news and surveys, `284` appointments, `9` agenda, `10` menus. |
| `6` account | `49` personal information, `148` document inbox, plus `22` child account in the parent space. |
| Parent additions | `90` parent-teacher meetings, `40` orientation group with `15` orientation choices. |

The initial research note places the lesson log on `88`. The official
mobile enum and demo payloads put homework on `88` and lesson content
on `89`. The declaration chooses the same page class for both.
