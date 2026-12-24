//! RFC 0112: a file the user chose goes from the page, through a command, to
//! a model as an attachment.
#![cfg(feature = "ai")]

use elyra::ai::{Ai, AiFake, Attachment};
use elyra::files::ChosenFile;
use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx};
use serde_json::json;

#[command]
async fn invoice_total(ctx: Ctx, file: ChosenFile) -> elyra::Result<String> {
    let reply = ctx
        .get::<Ai>()
        .chat()
        .attach(Attachment::from_path(&file))
        .prompt("What's the total, with VAT?")
        .await
        .map_err(|e| elyra::Error::command(e.to_string()))?;
    Ok(reply.text().to_owned())
}

#[tokio::test]
async fn a_chosen_file_is_read_and_a_path_from_the_page_is_not() {
    let dir = std::env::temp_dir().join(format!("elyra-attach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("invoice.csv");
    std::fs::write(&path, "item;sum\nlamp;500\n").unwrap();

    let fake = AiFake::new().text("625");
    let app = TestApp::new(
        App::new()
            .swap(Ai::fake(fake.clone()))
            .commands(commands![invoice_total]),
    );
    let chosen = ChosenFile::from_path(&path);
    let total: String = app
        .invoke("invoice_total", (chosen.clone(),))
        .await
        .unwrap();
    assert_eq!(total, "625");
    let block = &fake.requests()[0].messages[0]["content"][0];
    assert_eq!(block["title"], "invoice.csv");
    assert_eq!(block["source"]["data"], "item;sum\nlamp;500\n");

    // Not one the user chose: nothing is read, and nothing asked.
    let mut forged = serde_json::to_value(&chosen).unwrap();
    forged["id"] = json!("0000");
    let refused = app.invoke::<String>("invoice_total", (forged,)).await;
    assert!(refused.is_err());
    assert_eq!(fake.requests().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
