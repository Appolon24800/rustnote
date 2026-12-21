# Rustnote UI messages.

app-name = Rustnote
tab-home = Home
tab-timetable = Timetable
tab-homework = Homework
tab-grades = Grades
tab-more = More
tab-skills = Skills
tab-reports = Reports
tab-attendance = Attendance
tab-messages = Messages
tab-news = News
tab-menus = Lunch menus
tab-teachers = Teachers
tab-identity = Personal information
tab-settings = Settings
today = Today
tomorrow = Tomorrow
greeting = Hello, { $name }
see-all = See all
view-timetable = View timetable
today-lessons = Today's lessons
next-homework = Coming up
latest-grades = Recent grades
school-updates = School updates
unread-messages = { $plural ->
    [zero] No unread messages
    [one] { $count } unread message
   *[other] { $count } unread messages
    }
unread-news = { $plural ->
    [zero] No unread announcements
    [one] { $count } unread announcement
   *[other] { $count } unread announcements
    }
refresh = Refresh
retry = Try again
empty-title = Nothing here yet
empty-description = Try changing the filters.
reset-filter = Reset filters
load-error = Couldn't load data
resource-unavailable = The data is unavailable. Try again in a moment.
offline-age = Offline · Data from { $count } min ago
open-navigation = Open navigation
school-space = School space
back = Back
cancel-action = Cancel
close = Close
agenda = SCHEDULE
previous-week = Previous week
next-week = Next week
week-grid = Week grid
day-list = Day list
no-lessons = No lessons scheduled
no-lessons-description = There are no lessons for these dates.
back-today = Back to today
week-range = { $first } · { $last }
scheduled = Scheduled
modified = Changed
cancelled = Cancelled
modified-short = Changed
cancelled-short = Cancelled
in-progress = In progress
room = Room
attachments = Attachments
learning = Schoolwork
communication = Communication
school-life = School life
my-account = My account
intro-homework = Class assignments and due dates.
intro-grades = Averages and results by subject.
intro-skills = Assessments and skill levels by subject.
intro-reports = Reports from the class council.
intro-attendance = Your school attendance record.
intro-messages = Your conversations with the school.
intro-news = Announcements from the school.
intro-menus = This week's cafeteria lunches.
intro-teachers = Your class teachers.
intro-identity = Your contact details from the school.
intro-settings = Personalise Rustnote.
navigation = Visible menus
navigation-description = Choose which menus appear in navigation.
drawer-homework = Homework notebooks
drawer-student-administration = Student administration
drawer-grades = Grades
drawer-competencies = Competencies
drawer-my-data = My data
tab-contents-resources = Contents and resources
tab-assignment = Assignment
tab-pedagogical-forums = Pedagogical forums
tab-digital-textbooks = Digital textbooks
tab-notebook = Notebook
tab-my-grades = My grades
tab-gradebook = Gradebook
tab-report-card = Report card
tab-class-report-card = Class's report card
tab-old-report-cards = Old report cards
tab-my-evaluations = My evaluations
tab-periodic-assessment = Periodic assessment
tab-prior-assessments = Prior assessments
tab-discussions = Discussions
tab-information-surveys = Information & surveys
tab-my-meetings = My meetings
tab-menu = Menu
tab-account = Account
all = All
to-do = To do
done = Done
overdue = Overdue
homework-count = { $plural ->
    [zero] No assignments to do
    [one] { $count } assignment to do
   *[other] { $count } assignments to do
    }
completed-count = { $plural ->
    [zero] No assignments completed
    [one] { $count } assignment completed
   *[other] { $count } assignments completed
    }
mark-done = Mark as done
mark-undone = Mark as to do
homework-done = Homework marked as done
homework-undone = Homework moved to to do
term-one = Term 1
term-two = Term 2
term-three = Term 3
overall-average = Overall average
class-average = Class { $value }
mark-minimum = Min { $value }
mark-maximum = Max { $value }
grade-weight = Weight { $value }
mark-stats = Min { $min } · Max { $max } · Weight { $coef }
change = { $value } pt
grade-trend = Grade trend
level-one = Insufficient
level-two = Developing
level-three = Satisfactory
level-four = Advanced
level-distribution = Skill level distribution
evaluations = Assessments
published = Report published
unpublished = Report pending
published-on = Published on { $date }
unpublished-description = This term's report hasn't been published yet.
published-term = View the published report
view-report = Open report
download-hint = Teacher comments and subject record
download-report = Download report
absent-hours = { $count } h absent
attendance-summary = Attendance summary
attendance-count = { $absences } · { $delays } · { $punishments }
absence-count = { $plural ->
    [one] { $count } absence
   *[other] { $count } absences
    }
delay-count = { $plural ->
    [one] { $count } late arrival
   *[other] { $count } late arrivals
    }
punishment-count = { $plural ->
    [one] { $count } sanction
   *[other] { $count } sanctions
    }
absence = Absence
delay = Late arrival
punishment = Sanction
delays = Late arrivals
punishments = Sanctions
justified = Excused
unjustified = Unexcused
minutes = { $count } min
cached-age = Data saved { $count } min ago
access-denied = This account cannot access these records.
feature-unavailable = This feature is unavailable for this account.
request-timeout = The request timed out.
select-child = Select a child to view their records.
write-pending = Saving…
write-cache-failed = Change confirmed. The local copy could not be updated.
write-uncertain = The change could not be confirmed.
send-uncertain = Delivery was not confirmed. Check the conversation before sending again.
marked-read = Marked as read
confirm-remove-account = Remove this account from this device? Its password or token and its saved data go with it.
school-distance = { $town } · { $distance } km
lesson-time-range = { $start } – { $end }
time-format = { $clock }
grade-mark = { $score } / { $scale }
grade-missing = Missing
grade-absent = Absent
grade-absent-zero = Absent (0)
grade-excused = Excused
grade-unfit = Unfit
grade-not-returned = Not returned
grade-not-returned-zero = Not returned (0)
grade-congratulations = Congratulations
grade-ungraded = Ungraded
grade-comment-weight = { $comment } · Weight { $weight }
absences = Absences
empty-homework = No assignments in this period.
empty-grades = No grades have been published.
empty-skills = No skills have been assessed.
empty-attendance = No attendance or discipline events.
empty-messages = No conversations.
empty-news = No announcements or surveys.
empty-menus = No menus have been published.
empty-teachers = No teachers are listed.
empty-records = No records available.
refreshing = Refreshing…
opening-file = Opening file…
wallpaper-unavailable = Default colour
read = Read
unread = Unread
search-discussions = Search conversations
new-message = New message
choose-recipient = Choose a recipient
recipient = Recipient
subject = Subject
message = Message
send = Send
reply = Reply
compose-required = Enter a recipient, subject and message.
message-sent = Message sent
category-school = School life
category-administration = Office
category-culture = Culture
survey = Survey
survey-hint = Choose one answer.
vote-saved = Answer saved
selected = Selected
lunch = Lunch
vegetarian = Vegetarian
starter = Starter
main-course = Main course
side-dish = Side dish
dessert = Dessert
head-teacher = Form teacher
write-message = Message
identity-card = Identity
birthday = Date of birth
email = Email address
postal-address = Postal address
calendar = Calendar
ical = iCal link
copy = Copy
calendar-copied = iCal link copied
accounts = Accounts
account-management = Manage accounts on this device
appearance = Appearance
theme = Theme
system = System
light = Light
dark = Dark
colour = Theme colour
wallpaper = Wallpaper colour
seed-blue = Blue
seed-green = Green
seed-purple = Purple
seed-terracotta = Terracotta
reduce-motion = Reduce motion
enabled = On
disabled = Off
preferences = Preferences
language = Language
notifications = Notifications
notifications-hint = Choose categories
sync-interval = Sync interval
privacy = Privacy
biometric = Biometric lock
data = Data
clear-cache = Clear cache
cache-size = { $value } KB in memory
cache-cleared = Cache cleared
about = About
licences = Licences
version = Version { $value }
unofficial = Rustnote is a free and independent PRONOTE client. It has no affiliation with Index Éducation.
switch-account = Switch account
add-account = Add account
default-account = Default account
current-account = Current account
remove-account = Remove account
account-removed = Account removed
children = Children
student = Student
parent = Parent
account-setup = ADD AN ACCOUNT
welcome-title = Welcome to Rustnote
welcome-description = Choose how to connect to your PRONOTE account.
setup-qr = Scan a QR code
setup-search = Find my school
setup-address = Enter an address
choice-qr = From your PRONOTE account
choice-search = By name or nearby
choice-address = With the link from your school
open-demo = Try with demo data
setup-hint-qr = Use the simulated scanner and enter the four-digit code.
four-digit-code = Four-digit code
invalid-code = Enter exactly four digits.
setup-hint-search = Choose a school from the results.
search-school = School name or town
mock-location = Near Lyon · Demo
school-no-results = No schools found.
setup-hint-address = Paste the PRONOTE address provided by your school.
url-example = https://my-school.example/pronote/
continue = Continue
invalid-address = Check that the address starts with https:// and includes a domain name. Connections without encryption are refused.
setup-space = Choose an account type
setup-hint-space = Select the account type issued by your school.
student-space-hint = Your lessons, homework and results
parent-space-hint = Your children's accounts
setup-credentials = Sign in
setup-hint-credentials = Use the PRONOTE credentials provided by your school.
setup-hint-credentials-demo = For the demo, choose a username and use the password rustnote.
username = Username
password = Password
show-password = Show password
hide-password = Hide password
remember = Remember account
sign-in = Sign in
connecting = Connecting…
setup-connecting = Connecting
setup-hint-connecting = Rustnote is checking your credentials.
setup-portal = Sign in through the school portal
setup-hint-portal = Your school connects PRONOTE to its portal. Enter your credentials in the browser of Rustnote, and the app finishes the sign-in.
setup-hint-connecting-portal = Rustnote is finishing the sign-in with your school.
portal-space-hint = Sign-in through the school portal
open-portal = Open the school portal
setup-success = Account connected
setup-hint-success = Your account is ready. Find your lessons and homework on Home.
wrong-credentials = Incorrect username or password.
sign-in-required = This account needs a new sign-in. Sign in again to refresh your data.
no-network = No network connection. Check your internet access.
suspended-address = PRONOTE temporarily blocked this network's IP address. Try again later or contact your school.
rate-limited = PRONOTE is limiting requests. Try again later.
open-failed = Couldn't open the document.
open-no-app = No app can open this kind of file.
share-file = Share
share-failed = Couldn't share the file.
file-gone = The file is no longer on this device. Open it again to download it.
mock-document = Sample attachment in the demo.
report-saved = Report saved to temporary files.
date-format = { $day } { $month }
date-with-year = { $date } { $year }
full-date = { $weekday }, { $date }
day-1 = Monday
day-2 = Tuesday
day-3 = Wednesday
day-4 = Thursday
day-5 = Friday
day-6 = Saturday
day-7 = Sunday
day-short-1 = Mon
day-short-2 = Tue
day-short-3 = Wed
day-short-4 = Thu
day-short-5 = Fri
day-short-6 = Sat
day-short-7 = Sun
month-1 = January
month-2 = February
month-3 = March
month-4 = April
month-5 = May
month-6 = June
month-7 = July
month-8 = August
month-9 = September
month-10 = October
month-11 = November
month-12 = December
searching-schools = Looking for schools…

tab-agenda = Agenda
tab-lesson-log = Lesson log
tab-documents = Documents
intro-agenda = Events posted by the school.
intro-lesson-log = Lesson content published by teachers.
intro-documents = Documents published by the school.
empty-agenda = No events this week.
empty-lesson-log = No lesson content this week.
empty-documents = No published documents.
empty-digital-textbooks = No digital textbooks available.
empty-pedagogical-forums = No pedagogical forum topics.
empty-contents-resources = No content or resources available.

instance-unavailable = This school could not be reached.
instance-version = This version of PRONOTE is unsupported.
delegated-sign-in = Sign-in through the school portal is not possible here. Use a QR code from your PRONOTE account.
portal-cancelled = The sign-in through the school portal was cancelled.
portal-timeout = The school portal did not finish the sign-in in time. Try again.
portal-page = The sign-in did not end on the PRONOTE page of your school. Try again.
portal-refused = The school portal refused the sign-in. Check your credentials, then try again.
portal-no-token = The school gave no token for this app. Use a QR code from your PRONOTE account.
portal-failed = The sign-in through the school portal could not complete. Try again.
portal-unavailable = The in-app browser is not available on this device.
qr-scan-failed = No QR code was read. Try again or enter the school's address.
setup-finding-spaces = Looking up sign-in spaces
setup-hint-finding-spaces = Rustnote is checking which spaces are available at this address.
notification-categories = Notification categories
sync-minutes = { $count } min

next-up = Next up
ends-in = Ends in { $duration }
starts-in = In { $duration }
day-finished = Classes finished
duration-hours-minutes = { $hours }h { $minutes }m
duration-hours = { $hours }h
duration-minutes = { $minutes } min
free-period = Break · { $duration }
filter-with-count = { $label } ({ $count })
attachment-count = { $plural ->
    [one] { $count } attachment
   *[other] { $count } attachments
    }
by-subject = By subject
recent-grades = Recent grades
vs-class = { $value } vs class
grade-count = { $plural ->
    [one] { $count } grade
   *[other] { $count } grades
    }
simulate-grade = Simulate a grade
simulate-hint = Estimate based on published grades. It excludes optional and bonus work and assumes equal weights where none are given.
sim-score = Score
sim-out-of = Out of
sim-weight = Weight
sim-subject-result = Subject average: { $value } ({ $delta })
sim-overall-result = Overall average: { $value } ({ $delta })
sim-reset = Clear
lesson-homework = Homework for this class
today-lunch = Today's lunch
unjustified-count = { $plural ->
    [one] { $count } unexcused
   *[other] { $count } unexcused
    }
search-homework = Search homework or subject
search-lesson-log = Search lesson log
search-documents = Search documents
search-digital-textbooks = Search digital textbooks
search-pedagogical-forums = Search pedagogical forums
search-contents-resources = Search content and resources
pedagogical-resource = Pedagogical resource
search-grades = Search grades or subjects
search-evaluations = Search evaluations or subjects
search-reports = Search report subjects or comments
search-attendance = Search attendance records
search-news = Search information and surveys
search-menus = Search menu items
search-teachers = Search teachers or subjects
search-agenda = Search agenda events
copied = Copied
lesson-count = { $plural ->
    [one] { $count } class
   *[other] { $count } classes
    }
cancelled-count = { $plural ->
    [one] { $count } cancelled
   *[other] { $count } cancelled
    }
tomorrow-lessons = Tomorrow's lessons
next-lessons-on = Next lessons · { $date }
tomorrow-lunch = Tomorrow's lunch
next-lunch = Next lunch

school-restricted-hours = Your school limits access at this time. Some updates may appear later.
school-links = School links and contacts
documents-to-sign = { $plural ->
    [one] One document needs your signature in PRONOTE.
   *[other] { $count } documents need your signature in PRONOTE.
}
grade-assessment = Assessment
grade-class = Class average
grade-lowest = Lowest grade
grade-highest = Highest grade
grade-coefficient = Weight
grade-optional = Optional
grade-bonus = Bonus
