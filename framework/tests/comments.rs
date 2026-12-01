//! Comments on a record (RFC 0092) against real (temp-file) SQLite: posted
//! by the command's user, its mentions, a page at a time, changed only by
//! its author or a moderator.
#![cfg(feature = "database")]

use elyra::db::comments;
use elyra::db::history::{self, Actor};
use elyra::Database;

async fn db(tag: &str) -> Database {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("elyra-comments-{tag}-{nanos}.db"));
    Database::connect(&elyra::db::sqlite_url(&path))
        .await
        .unwrap()
}

fn ada() -> Actor {
    Actor {
        id: Some("7".into()),
        name: "Ada".into(),
    }
}

fn grace() -> Actor {
    Actor {
        id: Some("9".into()),
        name: "Grace".into(),
    }
}

#[tokio::test]
async fn a_comment_by_its_author_with_its_mentions() {
    let db = db("post").await;
    let posted = history::acting(
        Some(ada()),
        comments::post(
            &db,
            "invoices",
            "12",
            "  @[Grace](9), can you check the address?  ",
        ),
    )
    .await
    .unwrap();
    assert_eq!(posted.author, Some(ada()));
    assert_eq!(posted.body, "@[Grace](9), can you check the address?");
    assert_eq!(posted.mentions, [grace()]);
    assert_eq!(
        (posted.model.as_str(), posted.record.as_str()),
        ("invoices", "12")
    );
    assert_eq!(posted.edited_at, None);

    // Empty or too long: refused.
    assert!(comments::post(&db, "invoices", "12", "   ").await.is_err());
    let long = "x".repeat(comments::MAX_LENGTH + 1);
    assert!(comments::post(&db, "invoices", "12", &long).await.is_err());

    // Another record's aren't this one's.
    comments::post(&db, "invoices", "13", "elsewhere")
        .await
        .unwrap();
    let here = comments::list(&db, "invoices", "12", None, 25)
        .await
        .unwrap();
    assert_eq!(here.len(), 1);
}

#[tokio::test]
async fn a_page_at_a_time_newest_first() {
    let db = db("pages").await;
    let mut ids = Vec::new();
    for n in 1..=5 {
        let c = comments::post(&db, "invoices", "1", &format!("note {n}"))
            .await
            .unwrap();
        ids.push(c.id);
    }
    let first = comments::list(&db, "invoices", "1", None, 2).await.unwrap();
    assert_eq!(
        first.iter().map(|c| c.id).collect::<Vec<_>>(),
        [ids[4], ids[3]]
    );
    let next = comments::list(&db, "invoices", "1", Some(ids[3]), 2)
        .await
        .unwrap();
    assert_eq!(
        next.iter().map(|c| c.id).collect::<Vec<_>>(),
        [ids[2], ids[1]]
    );
}

#[tokio::test]
async fn only_its_author_or_a_moderator_changes_it() {
    let db = db("change").await;
    let c = history::acting(Some(ada()), comments::post(&db, "invoices", "1", "first"))
        .await
        .unwrap();

    // Grace may not; a moderator may.
    assert!(
        history::acting(Some(grace()), comments::edit(&db, c.id, "hers", false))
            .await
            .is_err()
    );
    let edited = history::acting(
        Some(ada()),
        comments::edit(&db, c.id, "@[Grace](9) second", false),
    )
    .await
    .unwrap();
    assert_eq!(edited.body, "@[Grace](9) second");
    assert_eq!(edited.mentions, [grace()]);
    assert!(edited.edited_at.is_some());
    let moderated = history::acting(Some(grace()), comments::edit(&db, c.id, "tidied", true))
        .await
        .unwrap();
    assert_eq!(moderated.body, "tidied");
    // Its author stays its author.
    assert_eq!(moderated.author, Some(ada()));

    assert!(
        history::acting(Some(grace()), comments::delete(&db, c.id, false))
            .await
            .is_err()
    );
    history::acting(Some(ada()), comments::delete(&db, c.id, false))
        .await
        .unwrap();
    assert!(comments::find(&db, c.id).await.unwrap().is_none());
    assert!(comments::delete(&db, c.id, true).await.is_err());
}
