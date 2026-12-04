# Request catalogue of the official mobile client

Generated on 2026-12-04 from the scripts the demonstration instance
(https://demo.index-education.net/pronote/, PRONOTE 2026.2.9) serves for the
mobile élève and parent spaces. Each request is a class registered under a
function name with `inscrire('<name>')`. The module column names the original
source file, which appears in the bundles as `fn:'<module>'`.

`docs/api/README.md` explains the layers. Per-request details live in the
feature documents under `docs/api/`.

| Function | Spaces | Request classes | Defined in module |
| --- | --- | --- | --- |
| `AccesSecurisePageProfil` | parent / élève | ObjetRequeteAccesSecurisePageProfil < ObjetRequeteConsultation | `objetrequeteaccessecurisepageprofil.js` |
| `AideContextuelleDyn` | parent / élève | ObjetRequeteAideContextuelleDyn < ObjetRequeteConsultation | `objetaidecontextuelle.js` |
| `annulation` | parent / élève | ObjetRequeteAnnulation < ObjetRequeteConsultation | `communicationproduit.js` |
| `Authentification` | parent / élève | — | `—` |
| `BulletinBIA` | parent / élève | ObjetRequeteBulletinBIA < ObjetRequeteConsultation | `objetrequetebulletinbia.js` |
| `CalculAutoNotesSelonCompetences` | parent / élève | ObjetRequeteCalculAutoNotesSelonCompetences < ObjetRequeteSaisie | `objetrequetecalculautonotesseloncompetences.js` |
| `CentraleNotifications` | parent / élève | ObjetRequeteCentraleNotifications < ObjetRequeteConsultation | `objetcentralenotifications.js` |
| `CloudAttente` | parent / élève | ObjetRequeteCloudAttente < ObjetRequeteConsultation | `objetrequetecloudattente.js` |
| `DernieresEvaluations` | parent / élève | ObjetRequeteDernieresEvaluations < ObjetRequeteConsultation | `objetrequetedernieresevaluations.js` |
| `DernieresNotes` | parent / élève | ObjetRequeteDernieresNotes < ObjetRequeteConsultation | `objetrequetedernieresnotes.js` |
| `DetailEvaluationsCompetences` | parent / élève | ObjetRequeteDetailEvaluationsCompetences < ObjetRequeteConsultation | `objetrequetedetailevaluationscompetences.js` |
| `DetailsPIEleve` | parent / élève | ObjetRequeteDetailsPIEleve < ObjetRequeteConsultation | `objetrequetedetailspieleve.js` |
| `donneesContenusCDT` | parent / élève | ObjetRequeteDonneesContenusCDT < ObjetRequeteConsultation | `objetrequetedonneescontenuscdt.js` |
| `FicheEleve` | parent / élève | ObjetRequeteFicheEleve < ObjetRequeteConsultation | `objetrequeteficheeleve.js` |
| `FonctionParametres` | parent / élève | — | `—` |
| `ForumPedagogique` | parent / élève | ObjetRequeteForumPedagogique < ObjetRequeteConsultation | `moteurforumpedagogique.js` |
| `GenerationPDF` | parent / élève | ObjetRequeteGenerationPDF < ObjetRequeteConsultation | `objetrequetegenerationpdf.js` |
| `GenerationURLRecherchePartenaire` | parent / élève | ObjetRequeteGenerationURLRecherchePartenaire < ObjetRequeteConsultation | `objetrequetegenerationurlrecherchepartenaire.js` |
| `GenererFichiersResultatsSondage` | parent / élève | ObjetRequeteGenererFichiersResultatsSondage < ObjetRequeteSaisie | `objetrequetegenererfichiersresultatssondage.js` |
| `Identification` | parent / élève | — | `—` |
| `InfosDynamiquesMarquerLu` | parent / élève | ObjetRequeteInfosDynamiquesMarquerLu < ObjetRequeteConsultation | `objetfenetre_messagedynamiquedemarrage.js` |
| `ListeConvocationsEleve` | parent / élève | ObjetRequeteListeConvocationsEleve < ObjetRequeteConsultation | `objetrequetelisteconvocationseleve.js` |
| `ListeDiffusion` | parent / élève | ObjetRequeteListeDiffusion < ObjetRequeteConsultation | `objetrequetelistediffusion.js` |
| `ListeElevesBIA` | parent / élève | ObjetRequeteListeElevesBIA < ObjetRequeteConsultation | `objetrequetelisteelevesbia.js` |
| `ListeEtapesDemarcheRechercheDeStage` | parent / élève | ObjetRequeteEtapesDemarcheRechercheDeStage < ObjetRequeteConsultation | `objetrequeteetapesdemarcherecherchedestage.js` |
| `listeManuelsRessourcesGranulaires` | parent / élève | ObjetRequeteListeManuelsRessourcesGranulaires < ObjetRequeteConsultation | `objetrequetelistemanuelsressourcesgranulaires.js` |
| `ListeMatieres` | parent / élève | ObjetRequeteListes_ListeMatieres < ObjetRequeteListes | `objetrequetelistes.js` |
| `ListeMessages` | parent / élève | ObjetRequeteListeMessages < ObjetRequeteConsultation | `objetrequetelistemessages.js` |
| `ListeOffresStages` | parent / élève | ObjetRequeteListeOffresStages < ObjetRequeteConsultation | `objetrequetelisteoffresstages.js` |
| `listeQCMCumuls` | parent / élève | ObjetRequeteListeQCMCumuls < ObjetRequeteConsultation | `objetrequetelisteqcmcumuls.js` |
| `ListeQCMQuestions` | parent / élève | ObjetRequeteQCMQuestions < ObjetRequeteConsultation | `objetrequeteqcmquestions.js` |
| `ListeRechercheDeStage` | parent / élève | ObjetRequeteRechercheDeStage < ObjetRequeteConsultation | `objetrequeterecherchedestage.js` |
| `listeRessourceKiosque` | parent / élève | ObjetRequetePanierRessourceKiosque < ObjetRequeteConsultation | `objetrequetepanierressourcekiosque.js` |
| `ListeRessourcesPourCommunication` | parent / élève | ObjetRequeteListeRessourcesPourCommunication < ObjetRequeteConsultation | `objetrequetelisteressourcespourcommunication.js` |
| `ListeServices` | parent / élève | ObjetRequeteListeServices < ObjetRequeteConsultation | `objetrequetelisteservices.js` |
| `ListeSondagesDeBiblioEtablissement` | parent / élève | ObjetRequeteListeSondagesDeBiblioEtablissement < ObjetRequeteConsultation | `objetrequetelistesondagesdebiblioetablissement.js` |
| `ListesSaisiesPourIncidents` | parent / élève | ObjetRequeteListesSaisiesPourIncidents < ObjetRequeteConsultation | `objetrequetelistessaisiespourincidents.js` |
| `ListeTousLesThemes` | parent / élève | ObjetRequeteListeTousLesThemes < ObjetRequeteConsultation | `objetrequetelistetouslesthemes.js` |
| `ManuelsNumeriques` | parent / élève | ObjetRequeteManuelsNumeriques < ObjetRequeteConsultation | `interfacemanuelsnumeriques_mobile.js` |
| `MediaCentre` | élève | ObjetRequeteMediaCentre < ObjetRequeteConsultation | `moteurmediacentre.js` |
| `MentionsLegales` | parent / élève | ObjetRequeteMentionsLegales < ObjetRequeteConsultation | `objetrequetementionslegales.js` |
| `MethodeCalculMoyenne` | parent / élève | ObjetRequeteMethodeCalculMoyenne < ObjetRequeteConsultation | `objetrequetemethodecalculmoyenne.js` |
| `Navigation` | parent / élève | ObjetRequeteNavigation < ObjetRequeteConsultation | `objetrequetenavigation.js` |
| `OAuth2Attente` | parent / élève | ObjetRequeteOAuth2Attente < ObjetRequeteConsultation | `utilitaireoauth2.js` |
| `PageActualites` | parent / élève | ObjetRequetePageActualites < ObjetRequeteConsultation | `objetrequetepageactualites.js` |
| `PageEmploiDuTemps` | parent / élève | ObjetRequetePageEmploiDuTemps < ObjetRequeteConsultation | `objetrequetepageemploidutemps.js` |
| `PageEmploiDuTemps_DomainePresence` | parent / élève | ObjetRequetePageEmploiDuTemps_DomainePresence < ObjetRequeteConsultation | `objetrequetepageemploidutemps_domainepresence.js` |
| `PageInfosPerso` | parent / élève | ObjetRequetePageInfosPerso < ObjetRequeteConsultation | `objetrequetepageinfosperso.js` |
| `PageMenus` | parent / élève | ObjetRequetePageMenus < ObjetRequeteConsultation | `objetrequetepagemenus.js` |
| `PageMesEnfants` | parent | ObjetRequetePageMesEnfants < ObjetRequeteConsultation | `objetrequetepagemesenfants.js` |
| `PageOrientations` | parent | ObjetRequetePageOrientations < ObjetRequeteConsultation | `objetrequetepageorientations.js` |
| `ParametresUtilisateur` | parent / élève | ObjetRequeteParametresUtilisateur < ObjetRequeteConsultation | `objetrequeteparametresutilisateur.js` |
| `PreferenceMessagerie` | parent / élève | ObjetRequetePreferenceMessagerie < ObjetRequeteConsultation | `objetpreferencemessagerie.js` |
| `RDV` | parent / élève | ObjetRequeteRDV < ObjetRequeteConsultation | `moteurrdv.js` |
| `RechercheEntreprise` | parent / élève | ObjetRequeteRechercheEntreprise < ObjetRequeteConsultation | `objetrequeterechercheentreprise.js` |
| `RecupererInfosConnexion` | parent / élève | — | `—` |
| `RencontresParentsProfs` | parent | ObjetRequeteRencontres < ObjetRequeteConsultation | `objetrequeterencontres.js` |
| `RessourceEDT` | parent / élève | ObjetRequeteRessourceEDT < ObjetRequeteConsultation | `objetrequeteressourceedt.js` |
| `SaisieAccepterReglement` | parent / élève | ObjetRequeteSaisieAccepterReglement < ObjetRequeteSaisie | `objetrequetesaisieaccepterreglement.js` |
| `SaisieAccueil` | parent / élève | ObjetRequeteSaisieAccueil < ObjetRequeteSaisie | `objetrequetesaisieaccueil.js` |
| `SaisieAccuseReceptionDocument` | parent / élève | ObjetRequeteSaisieAccuseReceptionDocument < ObjetRequeteSaisie | `objetrequetesaisieaccusereceptiondocument.js` |
| `SaisieActualitesNotification` | parent / élève | ObjetRequeteSaisieActualitesNotification < ObjetRequeteSaisie | `objetrequetesaisieactualitesnotification.js` |
| `SaisieAppliMobile` | parent / élève | ObjetRequeteSaisieAppliMobile < ObjetRequeteSaisie | `objetrequetesaisieapplimobile.js` |
| `SaisieAppreciation` | parent / élève | ObjetRequeteSaisieAppreciation < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieAvisProfesseur` | parent / élève | ObjetRequeteSaisieAvisProfesseur < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieAvisProfesseurParcoursup` | parent / élève | ObjetRequeteSaisieAvisProfesseurParcoursup < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieCommission` | parent / élève | ObjetRequeteSaisieCommission < ObjetRequeteSaisie | `objetrequetesaisiecommission.js` |
| `SaisieCompteEnfant` | parent | ObjetRequeteSaisieCompteEnfant < ObjetRequeteSaisie | `objetrequetesaisiecompteenfant.js` |
| `SaisieConsultationDocument` | parent / élève | ObjetRequeteSaisieConsultationDocument < ObjetRequeteSaisieConsultationDocumentCP | `objetrequetesaisieconsultationdocument.js` |
| `SaisieContactVieScolaire` | parent / élève | ObjetRequeteSaisieContactVieScolaire < ObjetRequeteSaisie | `utilitairecontactviescolaire.js` |
| `SaisieConvocationVieScolaire` | parent / élève | ObjetRequeteSaisieConvocation < ObjetRequeteSaisie | `objetrequetesaisieconvocation.js` |
| `SaisieDeconnexion` | parent / élève | ObjetRequeteSaisieDeconnexion < ObjetRequeteConsultation | `objetrequetesaisiedeconnexion.js` |
| `SaisieECTS` | parent / élève | ObjetRequeteSaisieECTS < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieElectionVotant` | parent / élève | ObjetRequeteSaisieElectionVotant < ObjetRequeteSaisie | `objetrequetesaisieelectionvotant.js` |
| `SaisieEltsPgme` | parent / élève | ObjetRequeteSaisieEltsPgme < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieEtiquetteMessage` | parent / élève | ObjetRequeteSaisieEtiquetteMessage < ObjetRequeteSaisie | `objetrequetesaisieetiquettemessage.js` |
| `SaisieEvolution` | parent / élève | ObjetRequeteSaisieEvolution < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieExportFichierProf` | parent / élève | ObjetRequeteSaisieExportFichierProf < ObjetRequeteSaisie | `objetrequetesaisieexportfichierprof.js` |
| `SaisieFicheEleve` | parent / élève | ObjetRequeteSaisieFicheEleve < ObjetRequeteSaisie | `objetrequetesaisieficheeleve.js` |
| `SaisieFicheStage` | parent / élève | ObjetRequeteSaisieFicheStage < ObjetRequeteSaisie | `objetrequetesaisiefichestage.js` |
| `SaisieFichierResultatsSondage` | parent / élève | ObjetRequeteSaisieFichierResultatsSondage < ObjetRequeteSaisie | `objetrequetesaisiefichierresultatssondage.js` |
| `SaisieForumPedagogique` | parent / élève | ObjetRequeteSaisieForumPedagogique < ObjetRequeteSaisie | `moteurforumpedagogique.js` |
| `SaisieImportFichierProf` | parent / élève | ObjetRequeteSaisieImportFichierProf < ObjetRequeteSaisie | `objetrequetesaisieimportfichierprof.js` |
| `SaisieInformations` | parent / élève | ObjetRequeteSaisieInformations < ObjetRequeteSaisie | `objetrequetesaisieinformations.js` |
| `SaisieListeThemes` | parent / élève | ObjetRequeteSaisieListeThemes < ObjetRequeteSaisie | `objetrequetesaisielistethemes.js` |
| `SaisieMemoEleve` | parent / élève | ObjetRequeteSaisieMemoEleve < ObjetRequeteSaisie | `objetrequetesaisiememoeleve.js` |
| `SaisieMotDePasseEleve` | parent | ObjetRequeteSaisieMotDePasseEleve < ObjetRequeteSaisie | `objetrequetesaisiemotdepasseeleve.js` |
| `SaisieMotifs` | parent / élève | ObjetRequeteSaisieMotifs < ObjetRequeteSaisie | `objetrequetesaisiemotifs.js` |
| `SaisieMoyNR` | parent / élève | ObjetRequeteSaisieMoyNR < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisieNoteLSU` | parent / élève | ObjetRequeteSaisieNoteLSU < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisiePanierRessourceKiosque` | parent / élève | ObjetRequeteSaisiePanierRessourceKiosque < ObjetRequeteSaisie | `objetrequetesaisiepanierressourcekiosque.js` |
| `SaisieParametresiCal` | parent / élève | ObjetRequeteSaisieParametresiCal < ObjetRequeteSaisie | `moteurparametresical.js` |
| `SaisieParametresUtilisateur` | parent / élève | ObjetRequeteSaisieParametresUtilisateur < ObjetRequeteConsultation | `objetparametresutilisateur.js` |
| `SaisieParametresUtilisateurBase` | parent / élève | ObjetRequeteSaisieParametresUtilisateurBase < ObjetRequeteSaisie | `objetrequetesaisieparametresutilisateurbase.js` |
| `SaisieParamSynchroAppClasse` | parent / élève | ObjetRequeteSaisieParamSynchroAppClasse < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisiePenseBete` | élève | ObjetRequeteSaisiePenseBete < ObjetRequeteSaisie | `widgetpensebete.js` |
| `SaisiePositionnement` | parent / élève | ObjetRequeteSaisiePositionnement < ObjetRequeteSaisie | `objetmoteurrelevebulletin.js` |
| `SaisiePreferenceMessagerie` | parent / élève | ObjetRequeteSaisiePreferenceMessagerie < ObjetRequeteSaisie | `objetpreferencemessagerie.js` |
| `SaisiePublicMessage` | parent / élève | ObjetRequeteSaisiePublicMessage < ObjetRequeteSaisie | `utilitairemessagerie.js` |
| `SaisieRechercheDeStage` | parent / élève | ObjetRequeteSaisieRechercheDeStage < ObjetRequeteSaisie | `objetrequetesaisierecherchedestage.js` |
| `SaisieRencontreAEuLieu` | parent | ObjetRequeteSaisieRencontreAEuLieu < ObjetRequeteSaisie | `objetrequetesaisierencontreaeulieu.js` |
| `SaisieRencontreDesiderata` | parent | ObjetRequeteSaisieRencontreDesiderata < ObjetRequeteSaisie | `objetrequetesaisierencontredesiderata.js` |
| `SaisieRencontreIndisponibilites` | parent | ObjetRequeteSaisieRencontreIndisponibilites < ObjetRequeteSaisie | `objetrequetesaisierencontreindisponibilites.js` |
| `SaisieServicesPeriscolairePourAbsence` | parent / élève | ObjetRequeteSaisieServicesPeriscolairePourAbsence < ObjetRequeteSaisie | `objetrequetesaisieservicesperiscolairepourabsence.js` |
| `SaisieStatutConnexion` | parent / élève | ObjetRequeteSaisieStatutConnexion < ObjetRequeteSaisie | `interfacedestmessageinstantane.js` |
| `SaisieTAFARendreEleve` | parent / élève | ObjetRequeteSaisieTAFARendreEleve < ObjetRequeteSaisie | `objetrequetesaisietafarendreeleve.js` |
| `SaisieTAFFaitEleve` | parent / élève | ObjetRequeteSaisieTAFFaitEleve < ObjetRequeteSaisie | `objetrequetesaisietaffaiteleve.js` |
| `SaisieTokenPush` | parent / élève | ObjetRequeteSaisieTokenPush < ObjetRequeteSaisie | `objetrequetesaisietokenpush.js` |
| `SaisieURLPartenaire` | parent / élève | ObjetRequeteSaisieURLPartenaire < ObjetRequeteSaisie | `objetrequetesaisieurlpartenaire.js` |
| `SaisieURLPartenaireCDI` | parent / élève | ObjetRequeteSaisieURLPartenaireCDI < ObjetRequeteSaisie | `objetrequetesaisieurlpartenairecdi.js` |
| `SaisieURLSSOVoteElec` | parent / élève | ObjetRequeteSaisieURLSSOVoteElec < ObjetRequeteSaisie | `objetrequetesaisieurlssovoteelec.js` |
| `SaisieVisio` | parent / élève | ObjetRequeteSaisieVisio < ObjetRequeteSaisie | `utilitairevisios.js` |
| `SessionRencontres` | parent | ObjetRequeteSessionRencontres < ObjetRequeteConsultation | `objetrequetesessionrencontres.js` |
| `URLSignataire` | parent / élève | ObjetRequeteURLSignataire < ObjetRequeteConsultation | `objetrequeteurlsignataire.js` |
| `ValidationAutoCompetences` | parent / élève | ObjetRequeteValidationAutoCompetences < ObjetRequeteSaisie | `objetrequetevalidationautocompetences.js` |
| `ValidationAutoPositionnement` | parent / élève | ObjetRequeteValidationAutoPositionnement < ObjetRequeteSaisie | `objetrequetevalidationautopositionnement.js` |
| `VerificationOrientations` | parent | ObjetRequeteVerificationOrientations < ObjetRequeteConsultation | `objetrequeteverificationorientations.js` |
| `VisioAttente` | parent / élève | ObjetRequeteVisioAttente < ObjetRequeteConsultation | `utilitairevisios.js` |
