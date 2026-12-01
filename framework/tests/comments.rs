//! Comments on a record (RFC 0092) against real (temp-file) SQLite: posted
//! by the command's user, its mentions, a page at a time, changed only by
//! its author or a moderator; across records for the activity (RFC 0093).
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
            Some("2041"),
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
    assert_eq!(posted.title.as_deref(), Some("2041"));

    // Empty or too long: refused.
    assert!(comments::post(&db, "invoices", "12", None, "   ")
        .await
        .is_err());
    let long = "x".repeat(comments::MAX_LENGTH + 1);
    assert!(comments::post(&db, "invoices", "12", None, &long)
        .await
        .is_err());

    // Another record's aren't this one's.
    comments::post(&db, "invoices", "13", None, "elsewhere")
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
        let c = comments::post(&db, "invoices", "1", None, &format!("note {n}"))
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
    let c = history::acting(
        Some(ada()),
        comments::post(&db, "invoices", "1", None, "first"),
    )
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

#[tokio::test]
async fn across_records_for_the_activity() {
    let db = db("activity").await;
    let first = history::acting(
        Some(ada()),
        comments::post(&db, "invoices", "1", Some("2041"), "Ada's"),
    )
    .await
    .unwrap();
    let second = history::acting(
        Some(grace()),
        comments::post(&db, "customers", "4", Some("Acme"), "Grace's"),
    )
    .await
    .unwrap();
    history::acting(
        Some(grace()),
        comments::post(&db, "notes", "9", None, "not asked for"),
    )
    .await
    .unwrap();
    let models = vec!["invoices".to_string(), "customers".to_string()];
    let ids = |list: Vec<comments::Comment>| list.iter().map(|c| c.id).collect::<Vec<_>>();

    // The models asked for, newest first, a page at a time.
    let filter = history::ActivityFilter {
        models: models.clone(),
        ..Default::default()
    };
    let all = comments::activity(&db, &filter, None, 25).await.unwrap();
    assert_eq!(ids(all.clone()), [second.id, first.id]);
    assert_eq!(all[0].title.as_deref(), Some("Acme"));
    let older = comments::activity(&db, &filter, Some(second.id), 25)
        .await
        .unwrap();
    assert_eq!(ids(older), [first.id]);

    // By an author; only when `commented` is among the actions asked for.
    let ada_s = history::ActivityFilter {
        models: models.clone(),
        user: Some("7".into()),
        ..Default::default()
    };
    assert_eq!(
        ids(comments::activity(&db, &ada_s, None, 25).await.unwrap()),
        [first.id]
    );
    let updates = history::ActivityFilter {
        models: models.clone(),
        actions: vec!["updated".into()],
        ..Default::default()
    };
    assert!(comments::activity(&db, &updates, None, 25)
        .await
        .unwrap()
        .is_empty());
    let commented = history::ActivityFilter {
        models: models.clone(),
        actions: vec!["commented".into()],
        ..Default::default()
    };
    assert_eq!(
        comments::activity(&db, &commented, None, 25)
            .await
            .unwrap()
            .len(),
        2
    );
    // No models is no comments.
    assert!(
        comments::activity(&db, &history::ActivityFilter::default(), None, 25)
            .await
            .unwrap()
            .is_empty()
    );

    // Who wrote them, each once.
    let authors = comments::authors(&db, &models).await.unwrap();
    assert_eq!(authors, [ada(), grace()]);
}
