//! Reminders told on this machine (RFC 0095): a local app's
//! [`elyra::db::reminders`](crate::db::reminders), shown by the OS when
//! they're due.
//!
//! ```ignore
//! App::new()
//!     .bind(db)
//!     .provider(RemindersProvider::new());
//! ```
//!
//! Once a minute, and once at start (a reminder due while the app was
//! closed is told when it opens), each reminder due and not yet told is
//! shown through the container's [`Notifier`]: "Reminder: 2041", its note
//! below. A click brings the app forward and opens the record's page,
//! `/{table}/{record}` unless [`RemindersProvider::path`] says otherwise.
//! Over Laravel the server tells them instead (`php artisan
//! elyra:reminders`), as its own notifications.

use std::sync::Arc;
use std::time::Duration;

use crate::container::Ctx;
use crate::db::reminders::{self, Reminder};
use crate::notifier::{Button, Notifier, Response, Shown};
use crate::Database;

/// The channel an in-app path reaches the router on, to be opened: the
/// notifications' own (RFC 0008), without needing the `backend` feature.
pub const NAVIGATE_CHANNEL: &str = "elyra:navigate";

/// How often the reminders due are looked for.
const EVERY: Duration = Duration::from_secs(60);

type PathOf = Arc<dyn Fn(&Reminder) -> String + Send + Sync>;

/// Tells this machine's reminders when they're due.
#[derive(Clone)]
pub struct RemindersProvider {
    path: PathOf,
}

impl Default for RemindersProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RemindersProvider {
    pub fn new() -> Self {
        Self {
            path: Arc::new(|r: &Reminder| format!("/{}/{}", r.model, r.record)),
        }
    }

    /// The in-app path a click on `reminder` opens: its record's page.
    pub fn path(mut self, path: impl Fn(&Reminder) -> String + Send + Sync + 'static) -> Self {
        self.path = Arc::new(path);
        self
    }

    /// Show each reminder due by `now` (unix seconds) and not yet told,
    /// and mark it told; how many were.
    pub async fn tell_due(&self, ctx: &Ctx, now: i64) -> crate::Result<usize> {
        let Some(db) = ctx.try_get::<Database>() else {
            return Ok(0);
        };
        let Some(notifier) = ctx.try_get::<Notifier>() else {
            return Ok(0);
        };
        let due = reminders::due(&db, now).await?;
        let translator = ctx.try_get::<crate::i18n::Translator>();
        // *Done* and *Snooze* (RFC 0104), in the app's words when it has them.
        let word = |key: &str, english: &str| match &translator {
            Some(t) if t.has(key) => t.get(key, &[]),
            _ => english.to_string(),
        };
        let buttons = vec![
            Button {
                id: "done".into(),
                label: word("elyra.reminders.done", "Done"),
            },
            Button {
                id: "snooze".into(),
                label: word("elyra.reminders.snooze", "Snooze"),
            },
        ];
        let runtime = tokio::runtime::Handle::try_current().ok();
        for reminder in &due {
            let title = reminder
                .title
                .clone()
                .unwrap_or_else(|| format!("#{}", reminder.record));
            let shown = Shown {
                title: match &translator {
                    Some(t) => t.get("elyra.reminders.due", &[("title", &title)]),
                    None => format!("Reminder: {title}"),
                },
                body: (!reminder.note.is_empty()).then(|| reminder.note.clone()),
            };
            let path = (self.path)(reminder);
            let weak = ctx.downgrade();
            let opened = move || {
                let Some(ctx) = weak.upgrade() else {
                    return;
                };
                if let Some(windows) = ctx.try_get::<crate::window::Windows>() {
                    windows.show(None);
                    windows.focus(None);
                }
                if let Some(bus) = ctx.try_get::<crate::event::EventBus>() {
                    let _ = bus.emit(NAVIGATE_CHANNEL, &path);
                }
            };
            // Pressed: done, or an hour on (RFC 0104), in the app's database;
            // nothing comes forward, and the live lists follow.
            let (db_for, runtime_for, id) = (db.clone(), runtime.clone(), reminder.id);
            let on: crate::notifier::OnResponse = Box::new(move |response| match response {
                Response::Clicked => opened(),
                Response::Pressed(button) => {
                    let Some(runtime) = runtime_for else {
                        return;
                    };
                    runtime.spawn(async move {
                        let done = match button.as_str() {
                            "done" => reminders::done(&db_for, id).await.map(|_| ()),
                            "snooze" => reminders::snooze(&db_for, id, unix_now() + SNOOZE)
                                .await
                                .map(|_| ()),
                            _ => Ok(()),
                        };
                        if let Err(e) = done {
                            crate::warn!(target: "elyra::reminders", "couldn't {button} reminder {id}: {e}");
                        }
                    });
                }
            });
            if let Err(e) = notifier.show_with(shown, buttons.clone(), Some(on)) {
                crate::debug!(target: "elyra::reminders", "not shown in the OS: {e}");
            }
            reminders::told(&db, reminder.id).await?;
        }
        Ok(due.len())
    }
}

/// How far *Snooze* in a reminder's notice moves it (RFC 0104): an hour.
pub const SNOOZE: i64 = 3600;

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl crate::Provider for RemindersProvider {
    fn boot(&self, ctx: &Ctx) {
        let me = self.clone();
        let weak = ctx.downgrade();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                // The first tick is at once: what was due while it was closed.
                every.tick().await;
                let Some(ctx) = weak.upgrade() else {
                    return;
                };
                if let Err(e) = me.tell_due(&ctx, unix_now()).await {
                    crate::debug!(target: "elyra::reminders", "couldn't tell the reminders: {e}");
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "backend")]
    #[test]
    fn the_same_channel_as_the_notifications() {
        assert_eq!(NAVIGATE_CHANNEL, crate::notifications::NAVIGATE_CHANNEL);
    }
    use crate::db::history::{self, Actor};

    #[tokio::test]
    async fn the_ones_due_are_shown_once_and_a_click_opens_the_record() {
        let path = std::env::temp_dir().join(format!(
            "elyra-reminders-told-{}.db",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db = Database::connect(&crate::db::sqlite_url(&path))
            .await
            .unwrap();
        let ada = Some(Actor {
            id: Some("7".into()),
            name: "Ada".into(),
        });
        history::acting(
            ada,
            reminders::set(
                &db,
                "invoices",
                "12",
                Some("2041"),
                1_000,
                "Call if not paid",
            ),
        )
        .await
        .unwrap();
        reminders::set(&db, "notes", "3", None, 5_000, "")
            .await
            .unwrap();
        let app = crate::testing::TestApp::new(crate::App::new().bind(db).swap(Notifier::fake()));
        let bus = app.get::<crate::event::EventBus>();
        let provider = RemindersProvider::new();

        assert_eq!(provider.tell_due(app.ctx(), 999).await.unwrap(), 0);
        assert_eq!(provider.tell_due(app.ctx(), 2_000).await.unwrap(), 1);
        let notifier = app.get::<Notifier>();
        notifier.assert_shown(|n| {
            n.title == "Reminder: 2041" && n.body.as_deref() == Some("Call if not paid")
        });
        // Told: not again.
        assert_eq!(provider.tell_due(app.ctx(), 2_000).await.unwrap(), 0);
        assert!(notifier.click(0));
        let batch: Vec<(String, serde_json::Value)> = rmp_serde::from_slice(
            &tokio::time::timeout(Duration::from_secs(5), bus.next_batch())
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(
            batch.contains(&(NAVIGATE_CHANNEL.to_string(), "/invoices/12".into())),
            "{batch:?}"
        );

        // A record without a title, by the app's own path.
        let custom = RemindersProvider::new().path(|r| format!("#/{}/{}", r.model, r.record));
        assert_eq!(custom.tell_due(app.ctx(), 6_000).await.unwrap(), 1);
        notifier.assert_shown(|n| n.title == "Reminder: #3" && n.body.is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn done_and_snooze_from_the_notice() {
        // RFC 0104: the notice's buttons, pressed in the OS, in the app's database.
        let path = std::env::temp_dir().join(format!(
            "elyra-reminders-buttons-{}.db",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db = Database::connect(&crate::db::sqlite_url(&path))
            .await
            .unwrap();
        let paid = reminders::set(&db, "invoices", "12", Some("2041"), 1_000, "")
            .await
            .unwrap();
        let later = reminders::set(&db, "invoices", "13", Some("2042"), 1_000, "")
            .await
            .unwrap();
        let app = crate::testing::TestApp::new(crate::App::new().bind(db).swap(Notifier::fake()));
        let db = app.get::<Database>();
        assert_eq!(
            RemindersProvider::new()
                .tell_due(app.ctx(), 2_000)
                .await
                .unwrap(),
            2
        );
        let notifier = app.get::<Notifier>();
        let ids: Vec<String> = notifier.buttons(0).into_iter().map(|b| b.id).collect();
        assert_eq!(ids, ["done", "snooze"]);
        assert_eq!(notifier.buttons(0)[1].label, "Snooze");

        let find = |id: i64| {
            let db = db.clone();
            async move {
                reminders::mine(&db, true, 50)
                    .await
                    .unwrap()
                    .into_iter()
                    .find(|r| r.id == id)
                    .unwrap()
            }
        };
        assert!(notifier.press(0, "done"));
        assert!(notifier.press(1, "snooze"));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let (a, b) = (find(paid.id).await, find(later.id).await);
            if a.done_at.is_some() && b.at > 2_000 {
                // An hour on from now, and to be told again.
                assert!(b.at >= unix_now() + SNOOZE - 60, "{b:?}");
                assert!(b.told_at.is_none() && b.done_at.is_none(), "{b:?}");
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "never: {a:?} {b:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}
