# Live provider review resolutions

Review of 2026-12-06 by Gemini 4 Neon, findings only, over `main` at
`e2eb4ce`: the live provider (`crates/rustnote/src/app/live`), the background
sync (`crates/rustnote/src/platform/sync.rs`), the sign-in controller and the
writes. Each finding was read against the code before a change was made. The
two findings of the device pass of the same night come at the end.

| # | Finding | State | Commit | What changed |
| --- | --- | --- | --- | --- |
| 1 | A failure before a write went out, such as an unreachable instance during the lookup of the record, came back as an error of the write. The controller maps that to an uncertain outcome, so a message sent offline closed the messaging of its account for the session, and the other writes reported an uncertain change. | Fixed | `47b252d` | `LiveProvider::submit` answers a failure that rose before the write as `WriteOutcome::Failed`. Test: `a_failure_before_the_write_went_out_is_not_uncertain`. |
| 2 | Opening an unread survey that the interface shows as plain content sent the read state, which the repository refuses for every survey. The interface answered "This account cannot access these records" each time. | Fixed | `1b2beab` | `Information.is_survey` says that the item is a survey whatever its form, and opening one never asks to mark it read. |
| 3a | The startup record took the lock of the connection without waiting, found it held by the reads of the new scope, and skipped the selection of the child in the account index. The background sync follows that index. | Fixed | `5bbd600` | The provider keeps the last user of each signed-in account beside its roster, and the startup record reads the child there. Test: `production_boot_replays_scoped_demo_records` checks the index. |
| 3b | A download held the connection of its account until the file was written. | Fixed | `53a881d` | The connection is released before the file is saved. |
| 4a | The background sync opened the page of an account with a mobile token without the flag of a direct sign-in, which the interface sets. On an instance that delegates its login to an ENT, the sync failed and asked to sign in again. | Fixed | `0eb923d` | `platform::sync::open_session` opens the session for the sync, with the flag for a token account. Test: `the_background_sync_opens_a_token_account_with_the_direct_sign_in_flag`. |
| 4b | The background sync announced every change and never read the categories the family muted in the settings. | Fixed | `7781fb6` | A change of a muted category is not announced and counts as delivered. Test: `a_muted_category_is_not_announced_and_stays_delivered`. |
| 5 | A sign-in that is cancelled or that times out while its account is being saved can leave the account saved while the interface reports the contrary. A retry then fails on the identifier of the account. | Fixed | `49b552e` | The worker runs every sign-in to its end, and the interface gives up on it in its own time with a timer of the controller. The reply of a sign-in nobody waits for, because the user left its screen or because its screen reported a timeout, puts a remembered account in the picker of accounts and takes back that timeout; a failure reports to nobody. A retry keeps the account the first sign-in saved when the credential is the same, since the saves run one at a time. Tests: `production_sign_in_that_ends_late_keeps_the_list_current`, `a_sign_in_to_a_saved_account_keeps_that_account`. A new mobile token still adds a second account for the same login: the account index cannot replace a credential. |
| 6 | A stored page kept after an error of the server was classified by comparing the text of the error in lower case. The text is in capitals, so the interface showed a problem of the resource and the session was not retired. | Fixed | `56ffdf2` | The comparison reads `HTTP 5`. Test: `a_stored_page_kept_after_a_failed_refresh_names_the_cause`. |
| 7 | The sign-in filed a session that the instance ended under the message of an unsupported version of the instance, against its own comment. | Fixed | `248c673` | The sign-in reports it as an instance that cannot be reached for the moment. |
| 8 | A session the user chose not to keep has no entry in the account index. The reads of its cache answered that access was refused, a session that ended came back as a refusal, and the startup record of the account remembered before was erased. | Fixed | `9afa348` | The reads of the cache take the copy the session keeps in memory, the connection remembers that its account is temporary, and the startup record keeps the account to open at the next start. Test: `a_session_that_is_not_kept_keeps_its_copy_and_ends_as_unavailable`. |
| 9 | A reply to a discussion without a subject was refused: the send asked for a subject that nobody could edit. | Fixed | `f41105a` | A reply needs a body only. |
| 10 | An assignment that is a quiz showed the done switch, and the repository refuses that write. | Fixed | `9c10e58` | `Homework.is_quiz` in the data layer, read from the quiz execution, and no switch for a quiz. Tests: `names_a_quiz_assignment`, `a_quiz_assignment_shows_no_done_switch`. |
| 11 | A download name whose extension fills the limit came out one byte too long. | Fixed | `8019a34` | Such a name is cut as a whole. Test: `a_long_download_name_is_cut_and_keeps_its_extension`. |
| 12 | A grade with a code the client does not interpret reached the notification as its raw text. | Fixed | `a711cfb` | The notification names it ungraded, as the interface does. Test: `special_grades_are_named_in_the_language_of_the_interface`. |

## Device pass of 2026-12-06

Seen on the Android 16 emulator with the release APK of `cbceaaf` and the
demonstration account, between 02:05 and 02:20 CET.

| Finding | State | Commit | What changed |
| --- | --- | --- | --- |
| A row of the homework lists named only the subject. Two assignments of one subject stood under each other with the same line; the text that told them apart was in the sheet only. | Fixed | `01c15d5` | A row whose first line is the subject shows the first line of the assignment text under it. Test: `homework_rows_name_the_assignment_under_its_subject`. |
| The line of Home that counts attendance read the short list of the home page and said 0 late arrivals where the Attendance page said 2. | Fixed | `6168963` | Home reads the attendance record, and a later home page leaves it in place. |

The same pass checked the sign-in by address, Home, the timetable and a
lesson sheet, the grades of a subject, the attendance, the messages, the
homework sheet and the done switch. The switch sent the write and the instance
acknowledged it; the assignment read back as not done, as the status page
already says of the demonstration instance.

## Verification

On `main` with the fixed commits, 2026-12-06 at 04:07 CET: `cargo fmt --all
-- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace` pass, with 256 tests and 6 ignored.

With the sign-in through the school portal and finding 5, on `4921ac8` on
2026-12-06 at 06:19 CET, the same three commands pass, with 275 tests and 6
ignored, and `CARGO_BUILD_JOBS=2 scripts/build-android.sh --debug --abi
x86_64` passes. On the retry of finding 5: a sign-in gives its account a
new identifier, so a retry did not fail on one in this code. It added a
second account for the same login. The replays cover what the finding
describes, the account saved behind a screen that reports the contrary,
and the retry, which now keeps the account the first sign-in saved.
