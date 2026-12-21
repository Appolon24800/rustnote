# Rustnote UI messages.

app-name = Rustnote
tab-home = Inicio
tab-timetable = Horario
tab-homework = Tareas
tab-grades = Notas
tab-more = Más
tab-skills = Competencias
tab-reports = Boletines
tab-attendance = Vida escolar
tab-messages = Mensajes
tab-news = Avisos y encuestas
tab-menus = Menús
tab-teachers = Profesorado
tab-identity = Datos personales
tab-settings = Ajustes
today = Hoy
tomorrow = Mañana
greeting = Hola, { $name }
see-all = Ver todo
view-timetable = Ver el horario
today-lessons = Clases de hoy
next-homework = Próximas tareas
latest-grades = Últimas notas
school-updates = Vida escolar
unread-messages = { $plural ->
    [zero] Ningún mensaje sin leer
    [one] { $count } mensaje sin leer
   *[other] { $count } mensajes sin leer
    }
unread-news = { $plural ->
    [zero] Ningún aviso sin leer
    [one] { $count } aviso sin leer
   *[other] { $count } avisos sin leer
    }
refresh = Actualizar
retry = Reintentar
empty-title = Sin resultados
empty-description = Prueba a cambiar los filtros.
reset-filter = Restablecer filtros
load-error = Error de carga
resource-unavailable = Datos no disponibles. Vuelve a intentarlo en unos instantes.
offline-age = Sin conexión · Datos de hace { $count } min
open-navigation = Abrir el menú
school-space = Espacio escolar
back = Atrás
cancel-action = Cancelar
close = Cerrar
agenda = AGENDA
previous-week = Semana anterior
next-week = Semana siguiente
week-grid = Vista semanal
day-list = Vista diaria
no-lessons = No hay clases previstas
no-lessons-description = El centro no ha publicado clases para estas fechas.
back-today = Volver a hoy
week-range = { $first } · { $last }
scheduled = Clase programada
modified = Modificada
cancelled = Cancelada
modified-short = Cambio
cancelled-short = Anulada
in-progress = En curso
room = Aula
attachments = Archivos adjuntos
learning = Estudios
communication = Comunicación
school-life = Vida escolar
my-account = Mi cuenta
intro-homework = Las tareas y los plazos de la clase.
intro-grades = Medias y resultados por materia.
intro-skills = Evaluaciones y niveles por materia.
intro-reports = Los boletines del consejo de clase.
intro-attendance = Tu registro de asistencia escolar.
intro-messages = Tus conversaciones con el centro.
intro-news = Los anuncios del centro.
intro-menus = Los almuerzos de esta semana en el comedor.
intro-teachers = El profesorado de tu clase.
intro-identity = Tus datos de contacto en el centro.
intro-settings = Personaliza Rustnote.
navigation = Menús visibles
navigation-description = Elige qué menús aparecen en la navegación.
drawer-homework = Cuadernos de tareas
drawer-student-administration = Administración escolar
drawer-grades = Notas
drawer-competencies = Competencias
drawer-my-data = Mis datos
tab-contents-resources = Contenidos y recursos
tab-assignment = Tarea
tab-pedagogical-forums = Foros pedagógicos
tab-digital-textbooks = Libros digitales
tab-notebook = Cuaderno
tab-my-grades = Mis notas
tab-gradebook = Libro de notas
tab-report-card = Boletín
tab-class-report-card = Boletín de la clase
tab-old-report-cards = Boletines anteriores
tab-my-evaluations = Mis evaluaciones
tab-periodic-assessment = Evaluación periódica
tab-prior-assessments = Evaluaciones anteriores
tab-discussions = Debates
tab-information-surveys = Información y encuestas
tab-my-meetings = Mis reuniones
tab-menu = Menú
tab-account = Cuenta
all = Todo
to-do = Pendientes
done = Hecho
overdue = Atrasado
homework-count = { $plural ->
    [zero] Ninguna tarea pendiente
    [one] { $count } tarea pendiente
   *[other] { $count } tareas pendientes
    }
completed-count = { $plural ->
    [zero] Ninguna tarea terminada
    [one] { $count } tarea terminada
   *[other] { $count } tareas terminadas
    }
mark-done = Marcar como hecha
mark-undone = Marcar como pendiente
homework-done = Tarea marcada como hecha
homework-undone = Tarea devuelta a pendientes
term-one = Trimestre 1
term-two = Trimestre 2
term-three = Trimestre 3
overall-average = Media general
class-average = Clase { $value }
mark-minimum = Mín. { $value }
mark-maximum = Máx. { $value }
grade-weight = Coef. { $value }
mark-stats = Mín. { $min } · Máx. { $max } · Coef. { $coef }
change = { $value } pt
grade-trend = Evolución de notas
level-one = Insuficiente
level-two = En desarrollo
level-three = Satisfactorio
level-four = Avanzado
level-distribution = Distribución de niveles
evaluations = Evaluaciones
published = Boletín publicado
unpublished = Boletín pendiente
published-on = Publicado el { $date }
unpublished-description = El boletín de este trimestre aún no se ha publicado.
published-term = Ver el boletín publicado
view-report = Abrir el boletín
download-hint = Comentarios y resultados por materia
download-report = Descargar el boletín
absent-hours = { $count } h de ausencia
attendance-summary = Resumen de asistencia
attendance-count = { $absences } · { $delays } · { $punishments }
absence-count = { $plural ->
    [one] { $count } ausencia
   *[other] { $count } ausencias
    }
delay-count = { $plural ->
    [one] { $count } retraso
   *[other] { $count } retrasos
    }
punishment-count = { $plural ->
    [one] { $count } sanción
   *[other] { $count } sanciones
    }
absence = Ausencia
delay = Retraso
punishment = Sanción
delays = Retrasos
punishments = Sanciones
justified = Justificada
unjustified = Sin justificar
minutes = { $count } min
cached-age = Datos guardados hace { $count } min
access-denied = Esta cuenta no tiene acceso a estos datos.
feature-unavailable = Esta función no está disponible para esta cuenta.
request-timeout = Se agotó el tiempo de espera de la solicitud.
select-child = Selecciona un estudiante para ver sus datos.
write-pending = Guardando…
write-cache-failed = Cambio confirmado. No se pudo actualizar la copia local.
write-uncertain = No se pudo confirmar el cambio.
send-uncertain = Envío sin confirmar. Revisa la conversación antes de volver a enviar.
marked-read = Marcado como leído
confirm-remove-account = ¿Quitar esta cuenta de este dispositivo? Su contraseña o token y sus datos guardados se van con ella.
school-distance = { $town } · { $distance } km
lesson-time-range = { $start } – { $end }
time-format = { $clock }
grade-mark = { $score } / { $scale }
grade-missing = Falta
grade-absent = Ausente
grade-absent-zero = Ausente (0)
grade-excused = Exento
grade-unfit = No apto
grade-not-returned = No entregado
grade-not-returned-zero = No entregado (0)
grade-congratulations = Felicitaciones
grade-ungraded = Sin calificar
grade-comment-weight = { $comment } · Coef. { $weight }
absences = Ausencias
empty-homework = No hay tareas en este período.
empty-grades = No se han publicado calificaciones.
empty-skills = No se han evaluado competencias.
empty-attendance = No hay incidencias de asistencia ni de disciplina.
empty-messages = No hay conversaciones.
empty-news = No hay avisos ni encuestas.
empty-menus = No se han publicado menús.
empty-teachers = No hay docentes en la lista.
empty-records = No hay datos disponibles.
refreshing = Actualizando…
opening-file = Abriendo archivo…
wallpaper-unavailable = Color predeterminado
read = Leídos
unread = Sin leer
search-discussions = Buscar una conversación
new-message = Nuevo mensaje
choose-recipient = Elegir un destinatario
recipient = Destinatario
subject = Asunto
message = Mensaje
send = Enviar
reply = Responder
compose-required = Introduce un destinatario, asunto y mensaje.
message-sent = Mensaje enviado
category-school = Vida escolar
category-administration = Administración
category-culture = Cultura
survey = Encuesta
survey-hint = Elige una respuesta.
vote-saved = Respuesta guardada
selected = Seleccionado
lunch = Almuerzo
vegetarian = Vegetariano
starter = Entrante
main-course = Plato principal
side-dish = Guarnición
dessert = Postre
head-teacher = Tutora de clase
write-message = Escribir
identity-card = Identidad
birthday = Fecha de nacimiento
email = Correo electrónico
postal-address = Dirección postal
calendar = Calendario
ical = Enlace iCal
copy = Copiar
calendar-copied = Enlace iCal copiado
accounts = Cuentas
account-management = Gestionar cuentas de este dispositivo
appearance = Apariencia
theme = Tema
system = Sistema
light = Claro
dark = Oscuro
colour = Color del tema
wallpaper = Color del fondo de pantalla
seed-blue = Azul
seed-green = Verde
seed-purple = Morado
seed-terracotta = Terracota
reduce-motion = Reducir animaciones
enabled = Activado
disabled = Desactivado
preferences = Preferencias
language = Idioma
notifications = Notificaciones
notifications-hint = Elegir categorías
sync-interval = Intervalo de sincronización
privacy = Privacidad
biometric = Bloqueo biométrico
data = Datos
clear-cache = Vaciar caché
cache-size = { $value } KB en memoria
cache-cleared = Caché vaciada
about = Acerca de
licences = Licencias
version = Versión { $value }
unofficial = Rustnote es un cliente libre e independiente para PRONOTE. No está afiliado a Index Éducation.
switch-account = Cambiar de cuenta
add-account = Añadir cuenta
default-account = Cuenta predeterminada
current-account = Cuenta activa
remove-account = Eliminar cuenta
account-removed = Cuenta eliminada
children = Hijos
student = Estudiante
parent = Familia
account-setup = AÑADIR UNA CUENTA
welcome-title = Te damos la bienvenida a Rustnote
welcome-description = Elige cómo conectar tu cuenta de PRONOTE.
setup-qr = Escanear un código QR
setup-search = Buscar mi centro
setup-address = Introducir una dirección
choice-qr = Desde tu cuenta de PRONOTE
choice-search = Por nombre o cerca de ti
choice-address = Con el enlace de tu centro
open-demo = Probar con datos de demostración
setup-hint-qr = Usa el escáner simulado e introduce el código de cuatro cifras.
four-digit-code = Código de cuatro cifras
invalid-code = Introduce exactamente cuatro cifras.
setup-hint-search = Elige un centro de los resultados.
search-school = Nombre del centro o localidad
mock-location = Cerca de Lyon · Demostración
school-no-results = No se han encontrado centros.
setup-hint-address = Pega la dirección de PRONOTE que te dio tu centro.
url-example = https://mi-centro.example/pronote/
continue = Continuar
invalid-address = Comprueba que la dirección empieza por https:// e incluye un nombre de dominio. Las conexiones sin cifrar se rechazan.
setup-space = Elegir un espacio
setup-hint-space = Selecciona el tipo de cuenta que te dio tu centro.
student-space-hint = Tus clases, tareas y resultados
parent-space-hint = Las cuentas de tus hijos
setup-credentials = Iniciar sesión
setup-hint-credentials = Utiliza las credenciales de PRONOTE que te ha dado tu centro.
setup-hint-credentials-demo = Para la demostración, elige un usuario y usa la contraseña rustnote.
username = Usuario
password = Contraseña
show-password = Mostrar contraseña
hide-password = Ocultar contraseña
remember = Recordar cuenta
sign-in = Iniciar sesión
connecting = Conectando…
setup-connecting = Conectando
setup-hint-connecting = Rustnote está comprobando tus credenciales.
setup-portal = Iniciar sesión por el portal del centro
setup-hint-portal = Tu centro conecta PRONOTE con su portal. Introduce tus credenciales en el navegador de Rustnote y la aplicación termina el inicio de sesión.
setup-hint-connecting-portal = Rustnote está terminando el inicio de sesión con tu centro.
portal-space-hint = Inicio de sesión por el portal del centro
open-portal = Abrir el portal del centro
setup-success = Cuenta conectada
setup-hint-success = Tu cuenta está lista. Consulta tus clases y tareas en Inicio.
wrong-credentials = Usuario o contraseña incorrectos.
no-network = Sin conexión de red. Comprueba tu acceso a Internet.
suspended-address = PRONOTE ha bloqueado temporalmente la dirección IP de esta red. Inténtalo más tarde o contacta con tu centro.
sign-in-required = Esta cuenta necesita un nuevo inicio de sesión. Vuelve a iniciar sesión para actualizar tus datos.
rate-limited = PRONOTE está limitando las solicitudes. Inténtalo más tarde.
open-failed = No se pudo abrir el documento.
open-no-app = Ninguna aplicación puede abrir este tipo de archivo.
share-file = Compartir
share-failed = No se pudo compartir el archivo.
file-gone = El archivo ya no está en este dispositivo. Ábrelo de nuevo para descargarlo.
mock-document = Archivo adjunto ficticio de la demostración.
report-saved = Boletín guardado en los archivos temporales.
date-format = { $day } de { $month }
date-with-year = { $date } de { $year }
full-date = { $weekday }, { $date }
day-1 = Lunes
day-2 = Martes
day-3 = Miércoles
day-4 = Jueves
day-5 = Viernes
day-6 = Sábado
day-7 = Domingo
day-short-1 = Lun.
day-short-2 = Mar.
day-short-3 = Mié.
day-short-4 = Jue.
day-short-5 = Vie.
day-short-6 = Sáb.
day-short-7 = Dom.
month-1 = enero
month-2 = febrero
month-3 = marzo
month-4 = abril
month-5 = mayo
month-6 = junio
month-7 = julio
month-8 = agosto
month-9 = septiembre
month-10 = octubre
month-11 = noviembre
month-12 = diciembre
searching-schools = Buscando centros…

tab-agenda = Agenda
tab-lesson-log = Diario de clase
tab-documents = Documentos
intro-agenda = Eventos publicados por el centro.
intro-lesson-log = Contenidos de clase publicados por el profesorado.
intro-documents = Documentos publicados por el centro.
empty-agenda = No hay eventos esta semana.
empty-lesson-log = No hay contenidos de clase esta semana.
empty-documents = No hay documentos publicados.
empty-digital-textbooks = No hay libros digitales disponibles.
empty-pedagogical-forums = No hay temas en los foros pedagógicos.
empty-contents-resources = No hay contenidos ni recursos disponibles.

instance-unavailable = No se ha podido contactar con este centro.
instance-version = Esta versión de PRONOTE no es compatible.
delegated-sign-in = El inicio de sesión por el portal del centro no es posible aquí. Usa un código QR desde tu cuenta de PRONOTE.
portal-cancelled = Se canceló el inicio de sesión por el portal del centro.
portal-timeout = El portal del centro no terminó el inicio de sesión a tiempo. Vuelve a intentarlo.
portal-page = El inicio de sesión no terminó en la página de PRONOTE de tu centro. Vuelve a intentarlo.
portal-refused = El portal del centro rechazó el inicio de sesión. Comprueba tus credenciales y vuelve a intentarlo.
portal-no-token = El centro no proporcionó un token para esta aplicación. Usa un código QR desde tu cuenta de PRONOTE.
portal-failed = El inicio de sesión por el portal del centro no pudo completarse. Vuelve a intentarlo.
portal-unavailable = El navegador integrado no está disponible en este dispositivo.
qr-scan-failed = No se ha leído ningún código QR. Inténtalo de nuevo o introduce la dirección del centro.
setup-finding-spaces = Buscando espacios de acceso
setup-hint-finding-spaces = Rustnote comprueba qué espacios están disponibles en esta dirección.
notification-categories = Categorías de notificaciones
sync-minutes = { $count } min

next-up = Próxima clase
ends-in = Termina en { $duration }
starts-in = En { $duration }
day-finished = Clases terminadas
duration-hours-minutes = { $hours } h { $minutes }
duration-hours = { $hours } h
duration-minutes = { $minutes } min
free-period = Pausa · { $duration }
filter-with-count = { $label } ({ $count })
attachment-count = { $plural ->
    [one] { $count } archivo adjunto
   *[other] { $count } archivos adjuntos
    }
by-subject = Por asignatura
recent-grades = Últimas notas
vs-class = { $value } vs clase
grade-count = { $plural ->
    [one] { $count } nota
   *[other] { $count } notas
    }
simulate-grade = Simular una nota
simulate-hint = Estimación basada en las notas publicadas. Excluye trabajos opcionales y bonificaciones. Si falta un coeficiente, se usa 1.
sim-score = Nota
sim-out-of = Sobre
sim-weight = Peso
sim-subject-result = Media asignatura: { $value } ({ $delta })
sim-overall-result = Media general: { $value } ({ $delta })
sim-reset = Borrar
lesson-homework = Deberes para esta clase
today-lunch = Menú de hoy
unjustified-count = { $plural ->
    [one] { $count } sin justificar
   *[other] { $count } sin justificar
    }
search-homework = Buscar deberes o asignatura
search-lesson-log = Buscar contenido de clase
search-documents = Buscar documentos
search-digital-textbooks = Buscar libros digitales
search-pedagogical-forums = Buscar en los foros pedagógicos
search-contents-resources = Buscar contenidos y recursos
pedagogical-resource = Recurso pedagógico
search-grades = Buscar notas o asignaturas
search-evaluations = Buscar evaluaciones o asignaturas
search-reports = Buscar asignaturas o comentarios
search-attendance = Buscar registros escolares
search-news = Buscar información y encuestas
search-menus = Buscar menús
search-teachers = Buscar profesores o asignaturas
search-agenda = Buscar eventos de la agenda
copied = Copiado
lesson-count = { $plural ->
    [one] { $count } clase
   *[other] { $count } clases
    }
cancelled-count = { $plural ->
    [one] { $count } cancelada
   *[other] { $count } canceladas
    }
tomorrow-lessons = Clases de mañana
next-lessons-on = Próximas clases · { $date }
tomorrow-lunch = Menú de mañana
next-lunch = Próximo menú

school-restricted-hours = El centro limita el acceso a esta hora. Algunas novedades pueden aparecer más tarde.
school-links = Enlaces y contactos útiles
documents-to-sign = { $plural ->
    [one] Un documento requiere tu firma en PRONOTE.
   *[other] { $count } documentos requieren tu firma en PRONOTE.
}
grade-assessment = Evaluación
grade-class = Media de la clase
grade-lowest = Nota más baja
grade-highest = Nota más alta
grade-coefficient = Coeficiente
grade-optional = Opcional
grade-bonus = Bonificación
