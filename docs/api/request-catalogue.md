# Request catalogue of the official mobile client

Generated on 2026-12-04 from the scripts the demonstration instance
(https://demo.index-education.net/pronote/, PRONOTE 2026.2.9) serves for the
mobile élève and parent spaces. Each request is a class registered under a
function name with `inscrire('<name>')`. The module column names the original
source file, which appears in the bundles as `fn:'<module>'`.

`docs/api/README.md` explains the layers. Per-request details live in the
feature documents under `docs/api/`.

The Rustnote column describes priority for students and parents. Core
requests support daily reads or session setup. Useful requests add
related features and writes. Optional requests serve less common
pages or shared fallbacks. No covers calls outside the client scope,
such as staff edits and official push registration. Registration in a
bundle does not establish server permission. The table includes
registrations from the deferred bundles that were missing from the
initial extraction.

| Function | Spaces | Request classes | Defined in module | Rustnote |
| --- | --- | --- | --- | --- |
| `AccesSecurisePageProfil` | parent / élève | ObjetRequeteAccesSecurisePageProfil < ObjetRequeteConsultation | `objetrequeteaccessecurisepageprofil.js` | useful |
| `AideContextuelleDyn` | parent / élève | ObjetRequeteAideContextuelleDyn < ObjetRequeteConsultation | `objetaidecontextuelle.js` | optional |
| `annulation` | parent / élève | ObjetRequeteAnnulation < ObjetRequeteConsultation | `communicationproduit.js` | no |
| `Authentification` | parent / élève | — | `—` | core |
| `BulletinBIA` | parent / élève | ObjetRequeteBulletinBIA < ObjetRequeteConsultation | `objetrequetebulletinbia.js` | useful |
| `BulletinCompetences` | parent / élève | ObjetRequeteBulletinCompetences < ObjetRequeteConsultation | `objetrequetebulletincompetences.js` | core |
| `CalculAutoNotesSelonCompetences` | parent / élève | ObjetRequeteCalculAutoNotesSelonCompetences < ObjetRequeteSaisie | `objetrequetecalculautonotesseloncompetences.js` | no |
| `CentraleNotifications` | parent / élève | ObjetRequeteCentraleNotifications < ObjetRequeteConsultation | `objetcentralenotifications.js` | core |
| `CloudAttente` | parent / élève | ObjetRequeteCloudAttente < ObjetRequeteConsultation | `objetrequetecloudattente.js` | no |
| `DernieresEvaluations` | parent / élève | ObjetRequeteDernieresEvaluations < ObjetRequeteConsultation | `objetrequetedernieresevaluations.js` | core |
| `DernieresNotes` | parent / élève | ObjetRequeteDernieresNotes < ObjetRequeteConsultation | `objetrequetedernieresnotes.js` | core |
| `DetailEvaluationsCompetences` | parent / élève | ObjetRequeteDetailEvaluationsCompetences < ObjetRequeteConsultation | `objetrequetedetailevaluationscompetences.js` | useful |
| `DetailsPIEleve` | parent / élève | ObjetRequeteDetailsPIEleve < ObjetRequeteConsultation | `objetrequetedetailspieleve.js` | optional |
| `donneesContenusCDT` | parent / élève | ObjetRequeteDonneesContenusCDT < ObjetRequeteConsultation | `objetrequetedonneescontenuscdt.js` | useful |
| `FicheEleve` | parent / élève | ObjetRequeteFicheEleve < ObjetRequeteConsultation | `objetrequeteficheeleve.js` | useful |
| `FonctionParametres` | parent / élève | — | `—` | core |
| `ForumPedagogique` | parent / élève | ObjetRequeteForumPedagogique < ObjetRequeteConsultation | `moteurforumpedagogique.js` | optional |
| `GenerationPDF` | parent / élève | ObjetRequeteGenerationPDF < ObjetRequeteConsultation | `objetrequetegenerationpdf.js` | useful |
| `GenerationURLRecherchePartenaire` | parent / élève | ObjetRequeteGenerationURLRecherchePartenaire < ObjetRequeteConsultation | `objetrequetegenerationurlrecherchepartenaire.js` | optional |
| `GenererFichiersResultatsSondage` | parent / élève | ObjetRequeteGenererFichiersResultatsSondage < ObjetRequeteSaisie | `objetrequetegenererfichiersresultatssondage.js` | no |
| `Identification` | parent / élève | — | `—` | core |
| `InfosDynamiquesMarquerLu` | parent / élève | ObjetRequeteInfosDynamiquesMarquerLu < ObjetRequeteConsultation | `objetfenetre_messagedynamiquedemarrage.js` | useful |
| `ListeAppreciations` | parent / élève | ObjetRequeteListes_ListeAppreciations < ObjetRequeteListes | `objetrequetelistes.js` | optional |
| `ListeConvocationsEleve` | parent / élève | ObjetRequeteListeConvocationsEleve < ObjetRequeteConsultation | `objetrequetelisteconvocationseleve.js` | useful |
| `ListeDiffusion` | parent / élève | ObjetRequeteListeDiffusion < ObjetRequeteConsultation | `objetrequetelistediffusion.js` | no |
| `ListeElevesBIA` | parent / élève | ObjetRequeteListeElevesBIA < ObjetRequeteConsultation | `objetrequetelisteelevesbia.js` | no |
| `ListeEtapesDemarcheRechercheDeStage` | parent / élève | ObjetRequeteEtapesDemarcheRechercheDeStage < ObjetRequeteConsultation | `objetrequeteetapesdemarcherecherchedestage.js` | optional |
| `listeManuelsRessourcesGranulaires` | parent / élève | ObjetRequeteListeManuelsRessourcesGranulaires < ObjetRequeteConsultation | `objetrequetelistemanuelsressourcesgranulaires.js` | optional |
| `ListeMatieres` | parent / élève | ObjetRequeteListes_ListeMatieres < ObjetRequeteListes | `objetrequetelistes.js` | useful |
| `ListeMessagerie` | parent / élève | ObjetRequeteListeMessagerie < ObjetRequeteConsultation | `objetrequetelistemessagerie.js` | core |
| `ListeMessages` | parent / élève | ObjetRequeteListeMessages < ObjetRequeteConsultation | `objetrequetelistemessages.js` | core |
| `ListeOffresStages` | parent / élève | ObjetRequeteListeOffresStages < ObjetRequeteConsultation | `objetrequetelisteoffresstages.js` | optional |
| `ListePaliers` | parent / élève | ObjetRequeteListes_ListePaliers < ObjetRequeteListes | `objetrequetelistes.js` | optional |
| `ListePeriodes` | parent / élève | ObjetRequeteListes_ListePeriodes < ObjetRequeteListes | `objetrequetelistes.js` | useful |
| `listeQCMCumuls` | parent / élève | ObjetRequeteListeQCMCumuls < ObjetRequeteConsultation | `objetrequetelisteqcmcumuls.js` | optional |
| `ListeQCMQuestions` | parent / élève | ObjetRequeteQCMQuestions < ObjetRequeteConsultation | `objetrequeteqcmquestions.js` | optional |
| `ListeRechercheDeStage` | parent / élève | ObjetRequeteRechercheDeStage < ObjetRequeteConsultation | `objetrequeterecherchedestage.js` | optional |
| `listeRessourceKiosque` | parent / élève | ObjetRequetePanierRessourceKiosque < ObjetRequeteConsultation | `objetrequetepanierressourcekiosque.js` | optional |
| `ListeRessourcesPourCommunication` | parent / élève | ObjetRequeteListeRessourcesPourCommunication < ObjetRequeteConsultation | `objetrequetelisteressourcespourcommunication.js` | useful |
| `ListeServices` | parent / élève | ObjetRequeteListeServices < ObjetRequeteConsultation | `objetrequetelisteservices.js` | useful |
| `ListeSondagesDeBiblioEtablissement` | parent / élève | ObjetRequeteListeSondagesDeBiblioEtablissement < ObjetRequeteConsultation | `objetrequetelistesondagesdebiblioetablissement.js` | optional |
| `ListesSaisiesPourIncidents` | parent / élève | ObjetRequeteListesSaisiesPourIncidents < ObjetRequeteConsultation | `objetrequetelistessaisiespourincidents.js` | no |
| `ListeTousLesThemes` | parent / élève | ObjetRequeteListeTousLesThemes < ObjetRequeteConsultation | `objetrequetelistetouslesthemes.js` | optional |
| `ListeTousPiliersDeCompetence` | parent / élève | ObjetRequeteListes_ListeTousPiliersDeCompetence < ObjetRequeteListes | `objetrequetelistes.js` | optional |
| `ManuelsNumeriques` | parent / élève | ObjetRequeteManuelsNumeriques < ObjetRequeteConsultation | `interfacemanuelsnumeriques_mobile.js` | optional |
| `MediaCentre` | élève | ObjetRequeteMediaCentre < ObjetRequeteConsultation | `moteurmediacentre.js` | optional |
| `MentionsLegales` | parent / élève | ObjetRequeteMentionsLegales < ObjetRequeteConsultation | `objetrequetementionslegales.js` | optional |
| `MethodeCalculMoyenne` | parent / élève | ObjetRequeteMethodeCalculMoyenne < ObjetRequeteConsultation | `objetrequetemethodecalculmoyenne.js` | useful |
| `Navigation` | parent / élève | ObjetRequeteNavigation < ObjetRequeteConsultation | `objetrequetenavigation.js` | core |
| `OAuth2Attente` | parent / élève | ObjetRequeteOAuth2Attente < ObjetRequeteConsultation | `utilitaireoauth2.js` | optional |
| `PageAccueil` | parent / élève | ObjetRequetePageAccueil < ObjetRequeteConsultation | `objetrequetepageaccueil.js` | core |
| `PageActualites` | parent / élève | ObjetRequetePageActualites < ObjetRequeteConsultation | `objetrequetepageactualites.js` | core |
| `PageActualitesResultats` | parent / élève | ObjetRequetePageActualitesResultats < ObjetRequeteConsultation | `objetrequetepageactualitesresultats.js` | optional |
| `PageAgenda` | parent / élève | ObjetRequetePageAgenda < ObjetRequeteConsultation | `objetrequetepageagenda.js` | useful |
| `PageBulletins` | parent / élève | ObjetRequetePageBulletins < ObjetRequeteConsultation | `objetrequetepagebulletins.js` | core |
| `PageCahierDeTexte` | parent / élève | ObjetRequetePageCahierDeTexte < ObjetRequeteConsultation | `objetrequetepagecahierdetexte.js` | core |
| `PageEmploiDuTemps_DomainePresence` | parent / élève | ObjetRequetePageEmploiDuTemps_DomainePresence < ObjetRequeteConsultation | `objetrequetepageemploidutemps_domainepresence.js` | useful |
| `PageEmploiDuTemps` | parent / élève | ObjetRequetePageEmploiDuTemps < ObjetRequeteConsultation | `objetrequetepageemploidutemps.js` | core |
| `PageEquipePedagogique` | parent / élève | ObjetRequetePageEquipePedagogique < ObjetRequeteConsultation | `objetrequetepageequipepedagogique.js` | useful |
| `PageInfosPerso` | parent / élève | ObjetRequetePageInfosPerso < ObjetRequeteConsultation | `objetrequetepageinfosperso.js` | useful |
| `PageMenus` | parent / élève | ObjetRequetePageMenus < ObjetRequeteConsultation | `objetrequetepagemenus.js` | useful |
| `PageMesEnfants` | parent | ObjetRequetePageMesEnfants < ObjetRequeteConsultation | `objetrequetepagemesenfants.js` | useful |
| `PageOrientations` | parent | ObjetRequetePageOrientations < ObjetRequeteConsultation | `objetrequetepageorientations.js` | optional |
| `PagePresence` | parent / élève | ObjetRequetePageVieScolaire < ObjetRequeteConsultation | `objetrequetepageviescolaire.js` | core |
| `PageReleve` | parent / élève | ObjetRequetePageReleve < _ObjetRequeteResultat | `objetrequetepagereleve.js` | useful |
| `ParametresUtilisateur` | parent / élève | ObjetRequeteParametresUtilisateur < ObjetRequeteConsultation | `objetrequeteparametresutilisateur.js` | core |
| `PreferenceMessagerie` | parent / élève | ObjetRequetePreferenceMessagerie < ObjetRequeteConsultation | `objetpreferencemessagerie.js` | useful |
| `RDV` | parent / élève | ObjetRequeteRDV < ObjetRequeteConsultation | `moteurrdv.js` | useful |
| `RechercheEntreprise` | parent / élève | ObjetRequeteRechercheEntreprise < ObjetRequeteConsultation | `objetrequeterechercheentreprise.js` | optional |
| `RecupererInfosConnexion` | parent / élève | — | `—` | optional |
| `RencontresParentsProfs` | parent | ObjetRequeteRencontres < ObjetRequeteConsultation | `objetrequeterencontres.js` | optional |
| `RessourceEDT` | parent / élève | ObjetRequeteRessourceEDT < ObjetRequeteConsultation | `objetrequeteressourceedt.js` | useful |
| `SaisieAccepterReglement` | parent / élève | ObjetRequeteSaisieAccepterReglement < ObjetRequeteSaisie | `objetrequetesaisieaccepterreglement.js` | optional |
| `SaisieAccueil` | parent / élève | ObjetRequeteSaisieAccueil < ObjetRequeteSaisie | `objetrequetesaisieaccueil.js` | useful |
| `SaisieAccuseReceptionDocument` | parent / élève | ObjetRequeteSaisieAccuseReceptionDocument < ObjetRequeteSaisie | `objetrequetesaisieaccusereceptiondocument.js` | optional |
| `SaisieActualites` | parent / élève | ObjetRequeteSaisieActualites < ObjetRequeteSaisie | `objetrequetesaisieactualites.js` | useful |
| `SaisieActualitesNotification` | parent / élève | ObjetRequeteSaisieActualitesNotification < ObjetRequeteSaisie | `objetrequetesaisieactualitesnotification.js` | no |
| `SaisieAppliMobile` | parent / élève | ObjetRequeteSaisieAppliMobile < ObjetRequeteSaisie | `objetrequetesaisieapplimobile.js` | no |
| `SaisieAppreciation` | parent / élève | ObjetRequeteSaisieAppreciation < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieAvisProfesseur` | parent / élève | ObjetRequeteSaisieAvisProfesseur < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieAvisProfesseurParcoursup` | parent / élève | ObjetRequeteSaisieAvisProfesseurParcoursup < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieCommission` | parent / élève | ObjetRequeteSaisieCommission < ObjetRequeteSaisie | `objetrequetesaisiecommission.js` | no |
| `SaisieCompteEnfant` | parent | ObjetRequeteSaisieCompteEnfant < ObjetRequeteSaisie | `objetrequetesaisiecompteenfant.js` | optional |
| `SaisieConsultationDocument` | parent / élève | ObjetRequeteSaisieConsultationDocument < ObjetRequeteSaisieConsultationDocumentCP | `objetrequetesaisieconsultationdocument.js` | optional |
| `SaisieContactVieScolaire` | parent / élève | ObjetRequeteSaisieContactVieScolaire < ObjetRequeteSaisie | `utilitairecontactviescolaire.js` | useful |
| `SaisieConvocationVieScolaire` | parent / élève | ObjetRequeteSaisieConvocation < ObjetRequeteSaisie | `objetrequetesaisieconvocation.js` | no |
| `SaisieDeconnexion` | parent / élève | ObjetRequeteSaisieDeconnexion < ObjetRequeteConsultation | `objetrequetesaisiedeconnexion.js` | core |
| `SaisieECTS` | parent / élève | ObjetRequeteSaisieECTS < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieElectionVotant` | parent / élève | ObjetRequeteSaisieElectionVotant < ObjetRequeteSaisie | `objetrequetesaisieelectionvotant.js` | optional |
| `SaisieEltsPgme` | parent / élève | ObjetRequeteSaisieEltsPgme < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieEtiquetteMessage` | parent / élève | ObjetRequeteSaisieEtiquetteMessage < ObjetRequeteSaisie | `objetrequetesaisieetiquettemessage.js` | useful |
| `SaisieEvolution` | parent / élève | ObjetRequeteSaisieEvolution < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieExportFichierProf` | parent / élève | ObjetRequeteSaisieExportFichierProf < ObjetRequeteSaisie | `objetrequetesaisieexportfichierprof.js` | no |
| `SaisieFicheEleve` | parent / élève | ObjetRequeteSaisieFicheEleve < ObjetRequeteSaisie | `objetrequetesaisieficheeleve.js` | no |
| `SaisieFicheStage` | parent / élève | ObjetRequeteSaisieFicheStage < ObjetRequeteSaisie | `objetrequetesaisiefichestage.js` | no |
| `SaisieFichierResultatsSondage` | parent / élève | ObjetRequeteSaisieFichierResultatsSondage < ObjetRequeteSaisie | `objetrequetesaisiefichierresultatssondage.js` | no |
| `SaisieForumPedagogique` | parent / élève | ObjetRequeteSaisieForumPedagogique < ObjetRequeteSaisie | `moteurforumpedagogique.js` | optional |
| `SaisieImportFichierProf` | parent / élève | ObjetRequeteSaisieImportFichierProf < ObjetRequeteSaisie | `objetrequetesaisieimportfichierprof.js` | no |
| `SaisieInformations` | parent / élève | ObjetRequeteSaisieInformations < ObjetRequeteSaisie | `objetrequetesaisieinformations.js` | useful |
| `SaisieListeThemes` | parent / élève | ObjetRequeteSaisieListeThemes < ObjetRequeteSaisie | `objetrequetesaisielistethemes.js` | no |
| `SaisieMemoEleve` | parent / élève | ObjetRequeteSaisieMemoEleve < ObjetRequeteSaisie | `objetrequetesaisiememoeleve.js` | no |
| `SaisieMessage` | parent / élève | ObjetRequeteSaisieMessage < ObjetRequeteSaisie | `objetrequetesaisiemessage.js` | useful |
| `SaisieMotDePasseEleve` | parent | ObjetRequeteSaisieMotDePasseEleve < ObjetRequeteSaisie | `objetrequetesaisiemotdepasseeleve.js` | optional |
| `SaisieMotifs` | parent / élève | ObjetRequeteSaisieMotifs < ObjetRequeteSaisie | `objetrequetesaisiemotifs.js` | no |
| `SaisieMoyNR` | parent / élève | ObjetRequeteSaisieMoyNR < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisieNoteLSU` | parent / élève | ObjetRequeteSaisieNoteLSU < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisiePanierRessourceKiosque` | parent / élève | ObjetRequeteSaisiePanierRessourceKiosque < ObjetRequeteSaisie | `objetrequetesaisiepanierressourcekiosque.js` | optional |
| `SaisieParametresiCal` | parent / élève | ObjetRequeteSaisieParametresiCal < ObjetRequeteSaisie | `moteurparametresical.js` | useful |
| `SaisieParametresUtilisateur` | parent / élève | ObjetRequeteSaisieParametresUtilisateur < ObjetRequeteConsultation | `objetparametresutilisateur.js` | useful |
| `SaisieParametresUtilisateurBase` | parent / élève | ObjetRequeteSaisieParametresUtilisateurBase < ObjetRequeteSaisie | `objetrequetesaisieparametresutilisateurbase.js` | no |
| `SaisieParamSynchroAppClasse` | parent / élève | ObjetRequeteSaisieParamSynchroAppClasse < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisiePenseBete` | élève | ObjetRequeteSaisiePenseBete < ObjetRequeteSaisie | `widgetpensebete.js` | optional |
| `SaisiePositionnement` | parent / élève | ObjetRequeteSaisiePositionnement < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` | no |
| `SaisiePreferenceMessagerie` | parent / élève | ObjetRequeteSaisiePreferenceMessagerie < ObjetRequeteSaisie | `objetpreferencemessagerie.js` | useful |
| `SaisiePublicMessage` | parent / élève | ObjetRequeteSaisiePublicMessage < ObjetRequeteSaisie | `utilitairemessagerie.js` | no |
| `SaisieRechercheDeStage` | parent / élève | ObjetRequeteSaisieRechercheDeStage < ObjetRequeteSaisie | `objetrequetesaisierecherchedestage.js` | optional |
| `SaisieRencontreAEuLieu` | parent | ObjetRequeteSaisieRencontreAEuLieu < ObjetRequeteSaisie | `objetrequetesaisierencontreaeulieu.js` | optional |
| `SaisieRencontreDesiderata` | parent | ObjetRequeteSaisieRencontreDesiderata < ObjetRequeteSaisie | `objetrequetesaisierencontredesiderata.js` | optional |
| `SaisieRencontreIndisponibilites` | parent | ObjetRequeteSaisieRencontreIndisponibilites < ObjetRequeteSaisie | `objetrequetesaisierencontreindisponibilites.js` | optional |
| `SaisieServicesPeriscolairePourAbsence` | parent / élève | ObjetRequeteSaisieServicesPeriscolairePourAbsence < ObjetRequeteSaisie | `objetrequetesaisieservicesperiscolairepourabsence.js` | no |
| `SaisieStatutConnexion` | parent / élève | ObjetRequeteSaisieStatutConnexion < ObjetRequeteSaisie | `interfacedestmessageinstantane.js` | no |
| `SaisieTAFARendreEleve` | parent / élève | ObjetRequeteSaisieTAFARendreEleve < ObjetRequeteSaisie | `objetrequetesaisietafarendreeleve.js` | useful |
| `SaisieTAFFaitEleve` | parent / élève | ObjetRequeteSaisieTAFFaitEleve < ObjetRequeteSaisie | `objetrequetesaisietaffaiteleve.js` | useful |
| `SaisieTokenPush` | parent / élève | ObjetRequeteSaisieTokenPush < ObjetRequeteSaisie | `objetrequetesaisietokenpush.js` | no |
| `SaisieURLPartenaire` | parent / élève | ObjetRequeteSaisieURLPartenaire < ObjetRequeteSaisie | `objetrequetesaisieurlpartenaire.js` | optional |
| `SaisieURLPartenaireCDI` | parent / élève | ObjetRequeteSaisieURLPartenaireCDI < ObjetRequeteSaisie | `objetrequetesaisieurlpartenairecdi.js` | optional |
| `SaisieURLSSOVoteElec` | parent / élève | ObjetRequeteSaisieURLSSOVoteElec < ObjetRequeteSaisie | `objetrequetesaisieurlssovoteelec.js` | optional |
| `SaisieVisio` | parent / élève | ObjetRequeteSaisieVisio < ObjetRequeteSaisie | `utilitairevisios.js` | optional |
| `SecurisationCompteDoubleAuth` | parent / élève | ObjetRequeteSecurisationCompteDoubleAuth < ObjetRequeteConsultation | `objetrequetesecurisationcompte.js` | core |
| `SecurisationComptePreference` | parent / élève | ObjetRequeteSecurisationComptePreference < ObjetRequeteConsultation | `objetrequetesecurisationcompte.js` | optional |
| `SessionRencontres` | parent | ObjetRequeteSessionRencontres < ObjetRequeteConsultation | `objetrequetesessionrencontres.js` | optional |
| `URLSignataire` | parent / élève | ObjetRequeteURLSignataire < ObjetRequeteConsultation | `objetrequeteurlsignataire.js` | optional |
| `ValidationAutoCompetences` | parent / élève | ObjetRequeteValidationAutoCompetences < ObjetRequeteSaisie | `objetrequetevalidationautocompetences.js` | no |
| `ValidationAutoPositionnement` | parent / élève | ObjetRequeteValidationAutoPositionnement < ObjetRequeteSaisie | `objetrequetevalidationautopositionnement.js` | no |
| `VerificationOrientations` | parent | ObjetRequeteVerificationOrientations < ObjetRequeteConsultation | `objetrequeteverificationorientations.js` | optional |
| `VisioAttente` | parent / élève | ObjetRequeteVisioAttente < ObjetRequeteConsultation | `utilitairevisios.js` | optional |
