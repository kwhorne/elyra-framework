//! Acting from the notification (RFC 0103): the app's own buttons on a kind
//! of notice, shown in the OS with it, pressed there: the handler runs as
//! the signed-in user, the notice is read, and a failure is a notice of its
//! own whose click opens the record. Against a `PusherFake`, an `HttpFake`
//! backend and a `Notifier::fake()`.
#![cfg(feature = "backend")]

use std::sync::Arc;
use std::time::Duration;

use elyra::auth::MemoryTokens;
use elyra::backend::Backend;
use elyra::broadcasting::PusherFake;
use elyra::http::{Http, HttpFake, Method};
use elyra::notifications::{NotificationActions, BROADCAST_EVENT};
use elyra::notifier::{Button, Notifier};
use elyra::store::Store;
use elyra::testing::TestApp;
use elyra::App;
use serde_json::{json, Value};

const BASE: &str = "https://crm.test";
const KEY: &str = "backend-token:https://crm.test";
const CHANNEL: &str = "private-App.Models.User.1";

fn laravel() -> HttpFake {
    HttpFake::new()
        .get(
            format!("{BASE}/api/user"),
            200,
            json!({ "id": 1, "name": "Grace" }),
        )
        .post(
            format!("{BASE}/api/broadcasting/auth"),
            200,
            json!({ "auth": "fake-key:signed-by-laravel" }),
        )
        .get(
            format!("{BASE}/api/notifications"),
            200,
            json!({ "data": [], "unread": 0, "next_page_url": null }),
        )
        // Invoice 2041 waits for Grace; 2042 was approved by someone else.
        .post(
            format!("{BASE}/api/invoices/2041/approval/approve"),
            200,
            json!({ "approval": { "state": "approved" } }),
        )
        .on(
            Method::Post,
            format!("{BASE}/api/invoices/2042/approval/approve"),
            409,
            json!({ "message": "Nothing waits for approval." }),
        )
        // A reminder's, done or snoozed (RFC 0104).
        .on(
            Method::Patch,
            format!("{BASE}/api/elyra/reminders/5"),
            200,
            json!({ "id": 5 }),
        )
        .post(format!("{BASE}/api/notifications/r/read"), 204, Value::Null)
        .post(format!("{BASE}/api/notifications/a/read"), 204, Value::Null)
        .post(format!("{BASE}/api/notifications/b/read"), 204, Value::Null)
}

/// What `make:resource --backend --approval` registers: *Approve*, through
/// the model's approve route.
fn actions() -> NotificationActions {
    NotificationActions::new().on(
        "approval:invoices",
        "approve",
        "Approve",
        |ctx, notice| async move {
            let id = notice.record_id()?;
            let _: Value = ctx
                .get::<Backend>()
                .post(format!("/api/invoices/{id}/approval/approve"))
                .json()
                .await?;
            Ok(())
        },
    )
}

async fn signed_in(fake: &HttpFake) -> (TestApp, PusherFake) {
    let pusher = PusherFake::start().await;
    let app = TestApp::new(
        App::new()
            .backend(
                Backend::new(BASE)
                    .broadcasting(pusher.config())
                    .notifications(),
            )
            .token_store(Arc::new(MemoryTokens::new().with(KEY, "7|earlier")))
            .notification_actions(
                actions().merge(NotificationActions::reminders("/api/elyra/reminders")),
            )
            .swap(Http::fake(fake.clone()))
            .swap(Notifier::fake())
            .swap(Store::fake()),
    );
    app.listen();
    pusher.wait_for_subscriptions(1).await;
    (app, pusher)
}

async fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(tokio::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn asked(id: &str, record: &str) -> Value {
    json!({
        "id": id,
        "type": "Elyra\\Backend\\Notifications\\ApprovalAsked",
        "title": format!("Ada asks you to approve invoice {record}"),
        "url": format!("/invoices/{record}"),
        "action": "approval",
        "model": "invoices",
        "record": record,
        "state": "waiting",
    })
}

#[tokio::test]
async fn approve_from_the_notice_in_the_os() {
    let fake = laravel();
    let (app, pusher) = signed_in(&fake).await;
    let notifier = app.get::<Notifier>();

    // An approval's notice has the app's button; another kind has none.
    pusher.broadcast(CHANNEL, BROADCAST_EVENT, asked("a", "2041"));
    pusher.broadcast(
        CHANNEL,
        BROADCAST_EVENT,
        json!({ "id": "x", "type": "invoice-paid", "title": "Invoice paid" }),
    );
    eventually("both shown", || notifier.shown().len() == 2).await;
    assert_eq!(
        notifier.buttons(0),
        [Button {
            id: "approve".into(),
            label: "Approve".into()
        }]
    );
    assert!(notifier.buttons(1).is_empty());

    // Pressed: approved as the user, the notice read, nothing brought forward.
    assert!(notifier.press(0, "approve"));
    eventually("approved", || {
        !fake
            .sent_to(
                "POST",
                &format!("{BASE}/api/invoices/2041/approval/approve"),
            )
            .is_empty()
    })
    .await;
    eventually("read", || {
        !fake
            .sent_to("POST", &format!("{BASE}/api/notifications/a/read"))
            .is_empty()
    })
    .await;
    let opened: Vec<String> = app.events_on("elyra:navigate").await;
    assert!(opened.is_empty(), "{opened:?}");
    // Answered once: a second press does nothing.
    assert!(!notifier.press(0, "approve"));
    // A button it doesn't have isn't pressed.
    assert!(!notifier.press(1, "approve"));
}

#[tokio::test]
async fn a_failure_is_a_notice_of_its_own_that_opens_the_record() {
    let fake = laravel();
    let (app, pusher) = signed_in(&fake).await;
    let notifier = app.get::<Notifier>();
    pusher.broadcast(CHANNEL, BROADCAST_EVENT, asked("b", "2042"));
    eventually("shown", || notifier.shown().len() == 1).await;

    assert!(notifier.press(0, "approve"));
    eventually("the failure shown", || notifier.shown().len() == 2).await;
    let failed = &notifier.shown()[1];
    assert_eq!(failed.title, "Couldn't approve");
    let body = failed.body.clone().unwrap();
    assert!(
        body.starts_with("Ada asks you to approve invoice 2042: ")
            && body.contains("Nothing waits for approval."),
        "{body}"
    );
    // Not read: it wasn't done.
    assert!(fake
        .sent_to("POST", &format!("{BASE}/api/notifications/b/read"))
        .is_empty());
    // Its click opens the record.
    assert!(notifier.click(1));
    eventually("opened", || {
        !fake
            .sent_to("POST", &format!("{BASE}/api/notifications/b/read"))
            .is_empty()
    })
    .await;
    let opened: Vec<String> = app.events_on("elyra:navigate").await;
    assert_eq!(opened, ["/invoices/2042"]);
}

#[test]
fn at_most_two_buttons_a_kind_and_one_models_own() {
    use elyra::notifications::Notification;
    let noop = |_, _| async { Ok(()) };
    let actions = NotificationActions::new()
        .on("approval:invoices", "approve", "Approve", noop)
        .on("approval:orders", "approve", "Approve order", noop)
        .on("approval", "open", "Open", noop)
        .on("approval", "later", "Later", noop)
        .on("assigned", "take", "Take", noop);
    let notice = |data: Value| Notification {
        id: "n".into(),
        kind: String::new(),
        data,
        read_at: None,
        created_at: None,
    };
    let labels = |n: &Notification| -> Vec<String> {
        actions.buttons(n).into_iter().map(|b| b.label).collect()
    };
    // An invoice's: its own Approve, then the first for every approval.
    let invoice = notice(json!({ "action": "approval", "model": "invoices", "record": "7" }));
    assert_eq!(labels(&invoice), ["Approve", "Open"]);
    // An order's: the order's own.
    let order = notice(json!({ "action": "approval", "model": "orders" }));
    assert_eq!(labels(&order), ["Approve order", "Open"]);
    assert_eq!(labels(&notice(json!({ "action": "assigned" }))), ["Take"]);
    assert!(labels(&notice(json!({ "action": "comment" }))).is_empty());
    // The record, as text and as a key.
    assert_eq!(invoice.record().as_deref(), Some("7"));
    assert_eq!(invoice.record_id().unwrap(), 7);
    assert!(order.record_id().is_err());
}

#[tokio::test]
async fn done_and_snooze_in_a_reminders_notice() {
    let fake = laravel();
    let (app, pusher) = signed_in(&fake).await;
    let notifier = app.get::<Notifier>();
    // `ReminderDue`'s data, with its kind (RFC 0104).
    pusher.broadcast(
        CHANNEL,
        BROADCAST_EVENT,
        json!({
            "id": "r",
            "type": "Elyra\\Backend\\Notifications\\ReminderDue",
            "title": "Reminder: 2041",
            "url": "/invoices/2041",
            "action": "reminder",
            "reminder": 5,
            "model": "invoices",
            "record": "2041",
        }),
    );
    eventually("shown", || notifier.shown().len() == 1).await;
    let labels: Vec<String> = notifier.buttons(0).into_iter().map(|b| b.label).collect();
    assert_eq!(labels, ["Done", "Snooze"]);

    assert!(notifier.press(0, "snooze"));
    let url = format!("{BASE}/api/elyra/reminders/5");
    eventually("snoozed", || !fake.sent_to("PATCH", &url).is_empty()).await;
    let sent = fake.sent_to("PATCH", &url);
    let body: Value = sent[0].body.clone().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let at = body["at"].as_i64().unwrap();
    assert!((now + 3500..=now + 3700).contains(&at), "{body}");
    eventually("read", || {
        !fake
            .sent_to("POST", &format!("{BASE}/api/notifications/r/read"))
            .is_empty()
    })
    .await;
}
