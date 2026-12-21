# Rustnote UI messages.

app-name = Rustnote
tab-home = Accueil
tab-timetable = Emploi du temps
tab-homework = Travail à faire
tab-grades = Notes
tab-more = Plus
tab-skills = Compétences
tab-reports = Bulletins
tab-attendance = Vie scolaire
tab-messages = Discussions
tab-news = Informations et sondages
tab-menus = Menus
tab-teachers = Équipe pédagogique
tab-identity = Informations personnelles
tab-settings = Réglages
today = Aujourd'hui
tomorrow = Demain
greeting = Bonjour { $name }
see-all = Tout voir
view-timetable = Voir l'emploi du temps
today-lessons = Cours du jour
next-homework = À faire bientôt
latest-grades = Dernières notes
school-updates = Vie de l'établissement
unread-messages = { $plural ->
    [zero] Aucun message non lu
    [one] { $count } message non lu
   *[other] { $count } messages non lus
    }
unread-news = { $plural ->
    [zero] Aucune information non lue
    [one] { $count } information non lue
   *[other] { $count } informations non lues
    }
refresh = Actualiser
retry = Réessayer
empty-title = Aucun résultat
empty-description = Essayez de modifier les filtres.
reset-filter = Réinitialiser les filtres
load-error = Chargement impossible
resource-unavailable = Les données sont indisponibles. Réessayez dans un instant.
offline-age = Hors ligne · Données d'il y a { $count } min
open-navigation = Ouvrir le menu
school-space = Espace scolaire
back = Retour
cancel-action = Annuler
close = Fermer
agenda = AGENDA
previous-week = Semaine précédente
next-week = Semaine suivante
week-grid = Vue semaine
day-list = Vue jour
no-lessons = Aucun cours prévu
no-lessons-description = Aucun cours n'est prévu aux dates affichées.
back-today = Revenir à aujourd'hui
week-range = { $first } · { $last }
scheduled = Cours prévu
modified = Modifié
cancelled = Annulé
modified-short = Modifié
cancelled-short = Annulé
in-progress = En cours
room = Salle
attachments = Pièces jointes
learning = Scolarité
communication = Communication
school-life = Vie scolaire
my-account = Mon compte
intro-homework = Les devoirs et les échéances de la classe.
intro-grades = Moyennes et résultats par matière.
intro-skills = Évaluations et niveaux de maîtrise par matière.
intro-reports = Les bulletins du conseil de classe.
intro-attendance = Le suivi de la vie scolaire.
intro-messages = Vos échanges avec l'établissement.
intro-news = Les informations et sondages de l'établissement.
intro-menus = Les déjeuners de la semaine à la cantine.
intro-teachers = Les enseignants de la classe.
intro-identity = Les coordonnées communiquées par l'établissement.
intro-settings = Personnalisez Rustnote.
navigation = Menus visibles
navigation-description = Choisissez les menus affichés dans la navigation.
drawer-homework = Cahiers de textes
drawer-student-administration = Vie scolaire
drawer-grades = Notes
drawer-competencies = Compétences
drawer-my-data = Mes données
tab-contents-resources = Contenus et ressources
tab-assignment = Travail à faire
tab-pedagogical-forums = Forums pédagogiques
tab-digital-textbooks = Manuels numériques
tab-notebook = Carnet de suivi
tab-my-grades = Mes notes
tab-gradebook = Relevé de notes
tab-report-card = Bulletin
tab-class-report-card = Bulletin de la classe
tab-old-report-cards = Anciens bulletins
tab-my-evaluations = Mes évaluations
tab-periodic-assessment = Bilan périodique
tab-prior-assessments = Évaluations précédentes
tab-discussions = Discussions
tab-information-surveys = Informations et sondages
tab-my-meetings = Mes réunions
tab-menu = Menu
tab-account = Compte
all = Tout
to-do = À faire
done = Fait
overdue = En retard
homework-count = { $plural ->
    [zero] Aucun devoir à faire
    [one] { $count } devoir à faire
   *[other] { $count } devoirs à faire
    }
completed-count = { $plural ->
    [zero] Aucun devoir terminé
    [one] { $count } devoir terminé
   *[other] { $count } devoirs terminés
    }
mark-done = Marquer comme fait
mark-undone = Marquer comme à faire
homework-done = Devoir marqué comme fait
homework-undone = Devoir remis à faire
term-one = Trimestre 1
term-two = Trimestre 2
term-three = Trimestre 3
overall-average = Moyenne générale
class-average = Classe { $value }
mark-minimum = Min. { $value }
mark-maximum = Max. { $value }
grade-weight = Coef. { $value }
mark-stats = Min. { $min } · Max. { $max } · Coef. { $coef }
change = { $value } pt
grade-trend = Évolution des notes
level-one = Insuffisant
level-two = Fragile
level-three = Satisfaisant
level-four = Très bonne maîtrise
level-distribution = Répartition des niveaux
evaluations = Évaluations
published = Bulletin publié
unpublished = Bulletin à venir
published-on = Publié le { $date }
unpublished-description = Le bulletin de cette période n'a pas encore été publié.
published-term = Voir le bulletin publié
view-report = Ouvrir le bulletin
download-hint = Appréciations et relevé par matière
download-report = Télécharger le bulletin
absent-hours = { $count } h d'absence
attendance-summary = Bilan de présence
attendance-count = { $absences } · { $delays } · { $punishments }
absence-count = { $plural ->
    [zero] { $count } absence
    [one] { $count } absence
   *[other] { $count } absences
    }
delay-count = { $plural ->
    [zero] { $count } retard
    [one] { $count } retard
   *[other] { $count } retards
    }
punishment-count = { $plural ->
    [zero] { $count } punition
    [one] { $count } punition
   *[other] { $count } punitions
    }
absence = Absence
delay = Retard
punishment = Punition
delays = Retards
punishments = Punitions
justified = Justifié
unjustified = Non justifié
minutes = { $count } min
cached-age = Données enregistrées il y a { $count } min
access-denied = Ce compte n'a pas accès à ces données.
feature-unavailable = Cette fonctionnalité n'est pas disponible pour ce compte.
request-timeout = Le délai de réponse est dépassé.
select-child = Sélectionnez un enfant pour afficher ses données.
write-pending = Enregistrement en cours…
write-cache-failed = Modification confirmée. Impossible d'actualiser la copie locale.
write-uncertain = Impossible de vérifier si la modification a été enregistrée.
send-uncertain = Envoi non confirmé. Vérifiez la discussion avant tout nouvel envoi.
marked-read = Marqué comme lu
confirm-remove-account = Retirer ce compte de cet appareil ? Son mot de passe ou son jeton et ses données enregistrées partent avec lui.
school-distance = { $town } · { $distance } km
lesson-time-range = { $start } – { $end }
time-format = { $clock }
grade-mark = { $score } / { $scale }
grade-missing = Manquant
grade-absent = Absent
grade-absent-zero = Absent (0)
grade-excused = Dispensé
grade-unfit = Inapte
grade-not-returned = Non rendu
grade-not-returned-zero = Non rendu (0)
grade-congratulations = Félicitations
grade-ungraded = Non noté
grade-comment-weight = { $comment } · Coef. { $weight }
absences = Absences
empty-homework = Aucun devoir dans cette période.
empty-grades = Aucune note publiée.
empty-skills = Aucune compétence évaluée.
empty-attendance = Aucun événement de vie scolaire.
empty-messages = Aucune discussion.
empty-news = Aucune information ni aucun sondage.
empty-menus = Aucun menu publié.
empty-teachers = Aucun enseignant indiqué.
empty-records = Aucune donnée disponible.
refreshing = Actualisation en cours…
opening-file = Ouverture du fichier…
wallpaper-unavailable = Couleur par défaut
read = Lus
unread = Non lus
search-discussions = Rechercher une discussion
new-message = Nouveau message
choose-recipient = Choisir un destinataire
recipient = Destinataire
subject = Objet
message = Message
send = Envoyer
reply = Répondre
compose-required = Renseignez le destinataire, l'objet et le message.
message-sent = Message envoyé
category-school = Vie de l'établissement
category-administration = Administration
category-culture = Culture
survey = Sondage
survey-hint = Choisissez une réponse.
vote-saved = Réponse enregistrée
selected = Sélectionné
lunch = Déjeuner
vegetarian = Végétarien
starter = Entrée
main-course = Plat principal
side-dish = Accompagnement
dessert = Dessert
head-teacher = Professeure principale
write-message = Écrire
identity-card = Identité
birthday = Date de naissance
email = Adresse e-mail
postal-address = Adresse postale
calendar = Calendrier
ical = Lien iCal
copy = Copier
calendar-copied = Lien iCal copié
accounts = Comptes
account-management = Gérer les comptes de cet appareil
appearance = Apparence
theme = Thème
system = Système
light = Clair
dark = Sombre
colour = Couleur du thème
wallpaper = Couleur du fond d'écran
seed-blue = Bleu
seed-green = Vert
seed-purple = Violet
seed-terracotta = Terracotta
reduce-motion = Réduire les animations
enabled = Activé
disabled = Désactivé
preferences = Préférences
language = Langue
notifications = Notifications
notifications-hint = Choisir les catégories
sync-interval = Intervalle de synchronisation
privacy = Confidentialité
biometric = Verrouillage biométrique
data = Données
clear-cache = Vider le cache
cache-size = { $value } Ko en mémoire
cache-cleared = Cache vidé
about = À propos
licences = Licences
version = Version { $value }
unofficial = Rustnote est une application libre et indépendante pour PRONOTE. Elle n'est pas affiliée à Index Éducation.
switch-account = Changer de compte
add-account = Ajouter un compte
default-account = Compte par défaut
current-account = Compte actif
remove-account = Supprimer le compte
account-removed = Compte supprimé
children = Enfants
student = Élève
parent = Parent
account-setup = AJOUTER UN COMPTE
welcome-title = Bienvenue dans Rustnote
welcome-description = Choisissez comment connecter votre espace PRONOTE.
setup-qr = Scanner un QR code
setup-search = Trouver mon établissement
setup-address = Saisir une adresse
choice-qr = Depuis votre espace PRONOTE
choice-search = Par nom ou à proximité
choice-address = Avec le lien fourni par l'établissement
open-demo = Essayer avec les données de démonstration
setup-hint-qr = Utilisez la simulation du scanner et saisissez le code à quatre chiffres.
four-digit-code = Code à quatre chiffres
invalid-code = Saisissez exactement quatre chiffres.
setup-hint-search = Choisissez un établissement dans les résultats.
search-school = Nom de l'établissement ou ville
mock-location = À proximité de Lyon · Démonstration
school-no-results = Aucun établissement trouvé.
setup-hint-address = Collez l'adresse PRONOTE communiquée par votre établissement.
url-example = https://mon-lycee.example/pronote/
continue = Continuer
invalid-address = Vérifiez que l'adresse commence par https:// et contient un nom de domaine. Les connexions non chiffrées sont refusées.
setup-space = Choisir un espace
setup-hint-space = Sélectionnez le type de compte fourni par votre établissement.
student-space-hint = Vos cours, devoirs et résultats
parent-space-hint = Les espaces de vos enfants
setup-credentials = Se connecter
setup-hint-credentials = Utilisez les identifiants PRONOTE fournis par votre établissement.
setup-hint-credentials-demo = Pour la démonstration, choisissez un identifiant et utilisez le mot de passe rustnote.
username = Identifiant
password = Mot de passe
show-password = Afficher le mot de passe
hide-password = Masquer le mot de passe
remember = Mémoriser le compte
sign-in = Se connecter
connecting = Connexion en cours…
setup-connecting = Connexion en cours
setup-hint-connecting = Rustnote vérifie vos identifiants.
setup-portal = Connexion par l'ENT
setup-hint-portal = Votre établissement connecte PRONOTE à son ENT. Vous saisissez vos identifiants dans le navigateur de Rustnote, puis l'application termine la connexion.
setup-hint-connecting-portal = Rustnote termine la connexion avec votre établissement.
portal-space-hint = Connexion par l'ENT de l'établissement
open-portal = Ouvrir l'ENT
setup-success = Compte connecté
setup-hint-success = Votre espace est prêt. Retrouvez les cours et devoirs sur l'accueil.
wrong-credentials = Identifiant ou mot de passe incorrect.
no-network = Pas de connexion réseau. Vérifiez votre accès à Internet.
suspended-address = PRONOTE a suspendu temporairement l'adresse IP de ce réseau. Réessayez plus tard ou contactez votre établissement.
sign-in-required = Ce compte nécessite une nouvelle connexion. Reconnectez-vous pour actualiser vos données.
rate-limited = PRONOTE limite les requêtes. Réessayez plus tard.
open-failed = Impossible d'ouvrir le document.
open-no-app = Aucune application ne peut ouvrir ce type de fichier.
share-file = Partager
share-failed = Impossible de partager le fichier.
file-gone = Le fichier n'est plus sur cet appareil. Ouvrez-le de nouveau pour le télécharger.
mock-document = Pièce jointe fictive dans la démonstration.
report-saved = Bulletin enregistré dans les fichiers temporaires.
date-format = { $day } { $month }
date-with-year = { $date } { $year }
full-date = { $weekday } { $date }
day-1 = Lundi
day-2 = Mardi
day-3 = Mercredi
day-4 = Jeudi
day-5 = Vendredi
day-6 = Samedi
day-7 = Dimanche
day-short-1 = Lun.
day-short-2 = Mar.
day-short-3 = Mer.
day-short-4 = Jeu.
day-short-5 = Ven.
day-short-6 = Sam.
day-short-7 = Dim.
month-1 = janvier
month-2 = février
month-3 = mars
month-4 = avril
month-5 = mai
month-6 = juin
month-7 = juillet
month-8 = août
month-9 = septembre
month-10 = octobre
month-11 = novembre
month-12 = décembre
searching-schools = Recherche d'établissements…

tab-agenda = Agenda
tab-lesson-log = Cahier de textes
tab-documents = Documents
intro-agenda = Les événements de l'établissement.
intro-lesson-log = Les contenus de cours publiés par les enseignants.
intro-documents = Les documents mis à disposition par l'établissement.
empty-agenda = Aucun événement cette semaine.
empty-lesson-log = Aucun contenu de cours cette semaine.
empty-documents = Aucun document publié.
empty-digital-textbooks = Aucun manuel numérique disponible.
empty-pedagogical-forums = Aucun sujet dans les forums pédagogiques.
empty-contents-resources = Aucun contenu ou ressource disponible.

instance-unavailable = Impossible de joindre cet établissement.
instance-version = Cette version de PRONOTE n'est pas prise en charge.
delegated-sign-in = La connexion par l'ENT n'est pas possible ici. Utilisez un QR code depuis votre espace PRONOTE.
portal-cancelled = La connexion à l'ENT a été annulée.
portal-timeout = L'ENT n'a pas terminé la connexion à temps. Réessayez.
portal-page = La connexion ne s'est pas terminée sur la page PRONOTE de l'établissement. Réessayez.
portal-refused = L'ENT a refusé la connexion. Vérifiez vos identifiants, puis réessayez.
portal-no-token = L'établissement n'a pas fourni de jeton pour cette application. Utilisez un QR code depuis votre espace PRONOTE.
portal-failed = La connexion par l'ENT n'a pas pu se terminer. Réessayez.
portal-unavailable = Le navigateur intégré n'est pas disponible sur cet appareil.
qr-scan-failed = Aucun code QR n'a été lu. Réessayez ou saisissez l'adresse de l'établissement.
setup-finding-spaces = Recherche des espaces
setup-hint-finding-spaces = Rustnote vérifie les espaces proposés à cette adresse.
notification-categories = Catégories de notifications
sync-minutes = { $count } min

next-up = Prochain cours
ends-in = Fin dans { $duration }
starts-in = Dans { $duration }
day-finished = Journée terminée
duration-hours-minutes = { $hours } h { $minutes }
duration-hours = { $hours } h
duration-minutes = { $minutes } min
free-period = Pause · { $duration }
filter-with-count = { $label } ({ $count })
attachment-count = { $plural ->
    [one] { $count } pièce jointe
   *[other] { $count } pièces jointes
    }
by-subject = Par matière
recent-grades = Dernières notes
vs-class = { $value } vs classe
grade-count = { $plural ->
    [one] { $count } note
   *[other] { $count } notes
    }
simulate-grade = Simuler une note
simulate-hint = Estimation basée sur les notes publiées, hors devoirs facultatifs et bonus. Les coefficients non précisés valent 1.
sim-score = Note
sim-out-of = Sur
sim-weight = Coeff.
sim-subject-result = Moyenne matière : { $value } ({ $delta })
sim-overall-result = Moyenne générale : { $value } ({ $delta })
sim-reset = Effacer
lesson-homework = Devoirs pour ce cours
today-lunch = Menu du jour
unjustified-count = { $plural ->
    [one] { $count } à justifier
   *[other] { $count } à justifier
    }
search-homework = Rechercher un devoir ou une matière
search-lesson-log = Rechercher un cours
search-documents = Rechercher un document
search-digital-textbooks = Rechercher un manuel numérique
search-pedagogical-forums = Rechercher dans les forums pédagogiques
search-contents-resources = Rechercher dans les contenus et ressources
pedagogical-resource = Ressource pédagogique
search-grades = Rechercher une note ou une matière
search-evaluations = Rechercher une évaluation ou une matière
search-reports = Rechercher une matière ou une appréciation
search-attendance = Rechercher dans la vie scolaire
search-news = Rechercher une information ou un sondage
search-menus = Rechercher dans les menus
search-teachers = Rechercher un enseignant ou une matière
search-agenda = Rechercher dans l'agenda
copied = Copié
lesson-count = { $plural ->
    [one] { $count } cours
   *[other] { $count } cours
    }
cancelled-count = { $plural ->
    [one] { $count } annulé
   *[other] { $count } annulés
    }
tomorrow-lessons = Cours de demain
next-lessons-on = Cours · { $date }
tomorrow-lunch = Menu de demain
next-lunch = Prochain menu

school-restricted-hours = Votre établissement limite l'accès à cette heure. Certaines informations peuvent apparaître plus tard.
school-links = Liens et contacts utiles
documents-to-sign = { $plural ->
    [one] Un document attend votre signature dans PRONOTE.
   *[other] { $count } documents attendent votre signature dans PRONOTE.
}
grade-assessment = Évaluation
grade-class = Moyenne de la classe
grade-lowest = Note la plus basse
grade-highest = Note la plus haute
grade-coefficient = Coefficient
grade-optional = Facultatif
grade-bonus = Bonus
