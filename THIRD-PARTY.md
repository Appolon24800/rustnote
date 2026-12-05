# Third-party components

Rustnote is distributed under GPL-3.0-or-later, see [LICENSE](LICENSE).
It contains or depends on the components below.

| Component | Used for | Licence | Where |
| --- | --- | --- | --- |
| [Slint](https://slint.dev) | the user interface | GPL-3.0-only OR Slint Royalty-free-2.0 OR Slint Software-3.0; used under the GPLv3 option | dependency, `Cargo.lock` |
| [Roboto](https://github.com/google/fonts/tree/main/ofl/roboto) | the embedded typeface | SIL Open Font License 1.1 | `ui/fonts/` |
| [pronotepy](https://github.com/bain3/pronotepy) | protocol notes kept for reference | MIT | `docs/reference/pronotepy/` |
| Rust crates | see `Cargo.lock` | MIT, Apache-2.0 or Unicode-3.0; all compatible with GPL-3.0 | dependencies |

The icons under `ui/icons/` are drawn for this project and carry the project
licence. The demonstration fixtures under `fixtures/demo/` come from the
public demonstration instance of Index Éducation and are sanitised.

The official PRONOTE application was studied to document the protocol. None
of its code, assets or text is part of this repository.
