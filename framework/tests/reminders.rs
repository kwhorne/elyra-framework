//! A reminder on a record (RFC 0095) against real (temp-file) SQLite: set
//! by the command's user and only theirs, the record's open ones, the
//! user's in order, done, snoozed, deleted, and the ones due to be told.
#![cfg(feature = "database")]

use elyra::db::history::{self, Actor};
use elyra::db::reminders;
use elyra::Database;

async fn db(tag: &str) -> Database {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("elyra-reminders-{tag}-{nanos}.db"));
    Database::connect(&elyra::db::sqlite_url(&path))
        .await
        .unwrap()
}

fn ada() -> Option<Actor> {
    Some(Actor {
        id: Some("7".into()),
        name: "Ada".into(),
    })
}

fn grace() -> Option<Actor> {
    Some(Actor {
        id: Some("9".into()),
        name: "Grace".into(),
    })
}

#[tokio::test]
async fn a_users_own_reminders() {
    let db = db("own").await;
    let later = history::acting(
        ada(),
        reminders::set(
            &db,
            "invoices",
            "12",
            Some("2041"),
            2_000,
            "  Call if not paid  ",
        ),
    )
    .await
    .unwrap();
    assert_eq!(later.note, "Call if not paid");
    assert_eq!(later.title.as_deref(), Some("2041"));
    assert_eq!((later.done_at, later.told_at), (None, None));
    let sooner = history::acting(
        ada(),
        reminders::set(&db, "invoices", "12", None, 1_000, ""),
    )
    .await
    .unwrap();
    history::acting(
        grace(),
        reminders::set(&db, "invoices", "12", None, 500, "hers"),
    )
    .await
    .unwrap();

    // The record's, the soonest first; only Ada's.
    let here = history::acting(ada(), reminders::of_record(&db, "invoices", "12"))
        .await
        .unwrap();
    assert_eq!(
        here.iter().map(|r| r.id).collect::<Vec<_>>(),
        [sooner.id, later.id]
    );

    // Grace may not change Ada's.
    assert!(history::acting(grace(), reminders::done(&db, later.id))
        .await
        .is_err());
    assert!(history::acting(grace(), reminders::delete(&db, later.id))
        .await
        .is_err());

    // Done: out of the record's, and last in hers with `done`.
    let done = history::acting(ada(), reminders::done(&db, sooner.id))
        .await
        .unwrap();
    assert!(done.done_at.is_some());
    let open = history::acting(ada(), reminders::mine(&db, false, 50))
        .await
        .unwrap();
    assert_eq!(open.iter().map(|r| r.id).collect::<Vec<_>>(), [later.id]);
    let all = history::acting(ada(), reminders::mine(&db, true, 50))
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|r| r.id).collect::<Vec<_>>(),
        [later.id, sooner.id]
    );

    // No time, or too long a note: refused.
    assert!(
        history::acting(ada(), reminders::set(&db, "invoices", "12", None, 0, ""))
            .await
            .is_err()
    );
    let long = "x".repeat(reminders::MAX_NOTE + 1);
    assert!(history::acting(
        ada(),
        reminders::set(&db, "invoices", "12", None, 10, &long)
    )
    .await
    .is_err());

    history::acting(ada(), reminders::delete(&db, later.id))
        .await
        .unwrap();
    assert!(history::acting(ada(), reminders::mine(&db, false, 50))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn due_told_once_and_again_when_snoozed() {
    let db = db("due").await;
    let r = history::acting(
        ada(),
        reminders::set(&db, "invoices", "1", None, 1_000, "pay"),
    )
    .await
    .unwrap();
    // An app's own (no one signed in) is due too.
    let app = reminders::set(&db, "notes", "3", None, 1_500, "")
        .await
        .unwrap();
    assert!(reminders::due(&db, 999).await.unwrap().is_empty());
    let due = reminders::due(&db, 2_000).await.unwrap();
    assert_eq!(due.iter().map(|r| r.id).collect::<Vec<_>>(), [r.id, app.id]);

    // Told: not due again.
    reminders::told(&db, r.id).await.unwrap();
    let due = reminders::due(&db, 2_000).await.unwrap();
    assert_eq!(due.iter().map(|r| r.id).collect::<Vec<_>>(), [app.id]);

    // Snoozed: due again at its new time.
    let snoozed = history::acting(ada(), reminders::snooze(&db, r.id, 3_000))
        .await
        .unwrap();
    assert_eq!((snoozed.at, snoozed.told_at), (3_000, None));
    assert!(!reminders::due(&db, 2_500)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == r.id));
    assert!(reminders::due(&db, 3_000)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == r.id));
    // The app's own is changed by the app.
    reminders::done(&db, app.id).await.unwrap();
}
