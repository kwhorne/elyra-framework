//! `elyra::security::may` (RFC 0090): an ability checked as a command that
//! takes it would be, for a command that serves several abilities' data.

use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx};

#[command]
async fn may_i(ctx: Ctx, ability: String) -> elyra::Result<bool> {
    Ok(elyra::security::may(&ctx, &ability))
}

#[tokio::test]
async fn what_the_app_grants_the_page() {
    let app = TestApp::new(
        App::new()
            .allow_ability("invoices.*")
            .allow_ability("notes.view")
            .commands(commands![may_i]),
    );
    for (ability, expected) in [
        ("invoices.view", true),
        ("invoices.update", true),
        ("notes.view", true),
        ("notes.update", false),
        ("customers.view", false),
    ] {
        let allowed: bool = app.invoke_ok("may_i", (ability.to_string(),)).await;
        assert_eq!(allowed, expected, "{ability}");
    }
}
