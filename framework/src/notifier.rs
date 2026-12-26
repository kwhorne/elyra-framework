//! Notifications in the OS (RFC 0008): the [`Notifier`] in the container,
//! which shows them and says when one was clicked. `App` binds the system's;
//! a test swaps in [`Notifier::fake`] and asserts on what was shown.
//!
//! ```ignore
//! let app = TestApp::new(app().swap(Notifier::fake()));
//! // …something that notifies…
//! app.get::<Notifier>().assert_shown(|n| n.title == "Invoice paid");
//! ```

use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

use parking_lot::Mutex;

/// What the OS shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub body: Option<String>,
}

/// Whether the user lets the app show notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    /// They do, or the OS has no such question: Linux, Windows, and an app
    /// that isn't bundled on macOS.
    Granted,
    Denied,
    /// They haven't been asked, or haven't answered.
    Undecided,
}

/// What to do when the user clicks it.
pub type OnClick = Box<dyn FnOnce() + Send>;

/// A button on a notification (RFC 0103): its id, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub label: String,
}

/// What the user did with a notification shown with buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    /// A click on the notification itself.
    Clicked,
    /// A press on the button with this id.
    Pressed(String),
}

/// What to do when the user clicks it or presses one of its buttons.
pub type OnResponse = Box<dyn FnOnce(Response) + Send>;

/// How many shown notifications are waited on for a click at a time; the
/// rest are shown all the same.
#[cfg(feature = "system")]
const MAX_WAITING: usize = 8;

/// The event the page hears a click on a notification on, once it listens.
pub(crate) const CLICKED: &str = "elyra:notify-clicked";

/// The longest `about`, in bytes: it's part of the notification's id.
const MAX_ABOUT: usize = 512;

/// The clicks on notifications that say what they're about, on their way to
/// the page: those from before it listens wait for it, as the one that
/// started the app does.
pub(crate) struct Clicks {
    waiting: Mutex<Option<Vec<String>>>,
}

impl Default for Clicks {
    fn default() -> Self {
        Self {
            waiting: Mutex::new(Some(Vec::new())),
        }
    }
}

impl Clicks {
    /// The user clicked one: the app comes forward, and the page hears what
    /// it was about.
    pub(crate) fn clicked(&self, ctx: &crate::Ctx, about: String) {
        if let Some(windows) = ctx.try_get::<crate::window::Windows>() {
            // `focus` alone leaves a minimized window where it is.
            windows.show(None);
            windows.focus(None);
        }
        if let Some(waiting) = self.waiting.lock().as_mut() {
            waiting.push(about);
            return;
        }
        if let Some(bus) = ctx.try_get::<crate::EventBus>() {
            let _ = bus.emit(CLICKED, &about);
        }
    }

    /// Those from before the page listened, once. Later ones go out on
    /// [`CLICKED`].
    pub(crate) fn take(&self) -> Vec<String> {
        self.waiting.lock().take().unwrap_or_default()
    }
}

/// Shows notifications in the OS. Cheap to clone.
#[derive(Clone)]
pub struct Notifier {
    kind: Kind,
}

/// One a fake was asked to show: it, its buttons, and what's done with the answer.
type Shows = Vec<(Shown, Vec<Button>, Option<OnResponse>)>;

/// What a fake was asked to show.
type Recorded = Arc<Mutex<Shows>>;

/// What the user of a fake says, and whether they were asked.
type Consent = Arc<Mutex<(Permission, bool)>>;

#[derive(Clone)]
enum Kind {
    System { waiting: Arc<AtomicUsize> },
    Fake(Recorded, Consent),
}

impl Default for Notifier {
    fn default() -> Self {
        Self::system()
    }
}

impl Notifier {
    /// The OS's notifications (the `system` feature; without it, showing one
    /// is an error). On macOS they need a bundled app.
    pub fn system() -> Self {
        Self {
            kind: Kind::System {
                waiting: Arc::new(AtomicUsize::new(0)),
            },
        }
    }

    /// One that records what it's asked to show, and shows nothing — for
    /// tests: `App::swap(Notifier::fake())`.
    pub fn fake() -> Self {
        Self {
            kind: Kind::Fake(
                Arc::new(Mutex::new(Vec::new())),
                Arc::new(Mutex::new((Permission::Granted, false))),
            ),
        }
    }

    /// Have the user of a fake stand at `permission` (fakes only; granted
    /// otherwise). Asked while undecided, they say yes.
    #[track_caller]
    pub fn with_permission(self, permission: Permission) -> Self {
        self.consent().lock().0 = permission;
        self
    }

    /// Whether the user lets the app show notifications, without asking them.
    pub async fn permission(&self) -> Permission {
        match &self.kind {
            Kind::Fake(_, consent) => consent.lock().0,
            Kind::System { .. } => system_permission().await,
        }
    }

    /// Ask the user to let the app show notifications, and wait for the
    /// answer: as long as they take. The OS asks once; after that, this
    /// answers what they said then, or have set since. Ask when it's clear
    /// what for. An app that never asks has the question put with its first
    /// notification, which is shown when they've said yes.
    pub async fn ask(&self) -> Permission {
        match &self.kind {
            Kind::Fake(_, consent) => {
                let mut consent = consent.lock();
                consent.1 = true;
                if consent.0 == Permission::Undecided {
                    consent.0 = Permission::Granted;
                }
                consent.0
            }
            Kind::System { .. } => system_ask().await,
        }
    }

    /// Whether the app asked (fakes only).
    #[track_caller]
    pub fn asked(&self) -> bool {
        self.consent().lock().1
    }

    /// Show `shown`, and run `on_click` if the user clicks it.
    pub fn show(&self, shown: Shown, on_click: Option<OnClick>) -> Result<(), String> {
        let on: Option<OnResponse> = on_click.map(|f| -> OnResponse {
            Box::new(move |response| {
                if response == Response::Clicked {
                    f()
                }
            })
        });
        self.show_with(shown, Vec::new(), on)
    }

    /// Show `shown` with `buttons` (RFC 0103), and run `on` with what the
    /// user did. The OS shows the buttons where it offers them (macOS and
    /// Linux); elsewhere, only the click.
    pub fn show_with(
        &self,
        shown: Shown,
        buttons: Vec<Button>,
        on: Option<OnResponse>,
    ) -> Result<(), String> {
        match &self.kind {
            Kind::Fake(recorded, _) => {
                recorded.lock().push((shown, buttons, on));
                Ok(())
            }
            Kind::System { waiting } => system_show(shown, buttons, on, waiting.clone()),
        }
    }

    /// Show `shown`, which is `about` something of the app's: an id or a path,
    /// at most 512 bytes. A click on it brings the app forward, and the page
    /// hears `about` in `onNotifyClicked(..)`. In a bundled app on macOS, also
    /// when the app has quit since: the click starts it.
    pub fn show_about(
        &self,
        ctx: &crate::Ctx,
        shown: Shown,
        about: impl Into<String>,
    ) -> Result<(), String> {
        let about = about.into();
        if about.len() > MAX_ABOUT {
            return Err(format!(
                "what a notification is about is at most {MAX_ABOUT} bytes: give an id"
            ));
        }
        #[cfg(all(feature = "system", target_os = "macos"))]
        if matches!(self.kind, Kind::System { .. }) && bundled::is_bundled() {
            return bundled::show_about(shown, &about);
        }
        let ctx = ctx.downgrade();
        self.show(
            shown,
            Some(Box::new(move || {
                let Some(ctx) = ctx.upgrade() else { return };
                if let Some(clicks) = ctx.try_get::<Clicks>() {
                    clicks.clicked(&ctx, about);
                }
            })),
        )
    }

    #[track_caller]
    fn recorded(&self) -> &Mutex<Shows> {
        match &self.kind {
            Kind::Fake(recorded, _) => recorded,
            Kind::System { .. } => {
                panic!("notification assertions need a fake: bind Notifier::fake() (App::swap)")
            }
        }
    }

    #[track_caller]
    fn consent(&self) -> &Mutex<(Permission, bool)> {
        match &self.kind {
            Kind::Fake(_, consent) => consent,
            Kind::System { .. } => {
                panic!("a notification permission to set needs a fake: Notifier::fake()")
            }
        }
    }

    /// Everything shown so far, in order (fakes only).
    #[track_caller]
    pub fn shown(&self) -> Vec<Shown> {
        self.recorded()
            .lock()
            .iter()
            .map(|(s, _, _)| s.clone())
            .collect()
    }

    /// The buttons the `index`th one shown has (fakes only).
    #[track_caller]
    pub fn buttons(&self, index: usize) -> Vec<Button> {
        self.recorded()
            .lock()
            .get(index)
            .map(|(_, buttons, _)| buttons.clone())
            .unwrap_or_default()
    }

    /// Press the button `id` on the `index`th one shown, as the user would
    /// (fakes only). `false` when there's no such one or button, or it was
    /// answered already.
    #[track_caller]
    pub fn press(&self, index: usize, id: &str) -> bool {
        let on = {
            let mut recorded = self.recorded().lock();
            match recorded.get_mut(index) {
                Some((_, buttons, on)) if buttons.iter().any(|b| b.id == id) => on.take(),
                _ => None,
            }
        };
        match on {
            Some(f) => {
                f(Response::Pressed(id.to_string()));
                true
            }
            None => false,
        }
    }

    /// Assert one shown matches, and return it (fakes only).
    #[track_caller]
    pub fn assert_shown(&self, matches: impl Fn(&Shown) -> bool) -> Shown {
        let shown = self.shown();
        match shown.iter().find(|s| matches(s)) {
            Some(s) => s.clone(),
            None => panic!("expected a notification to be shown; shown: {shown:?}"),
        }
    }

    /// Assert nothing was shown (fakes only).
    #[track_caller]
    pub fn assert_nothing_shown(&self) {
        let shown = self.shown();
        assert!(
            shown.is_empty(),
            "expected no notification; shown: {shown:?}"
        );
    }

    /// Click the `index`th one shown, as the user would (fakes only). `false`
    /// when there's no such one, or it was clicked already.
    #[track_caller]
    pub fn click(&self, index: usize) -> bool {
        let on = self
            .recorded()
            .lock()
            .get_mut(index)
            .and_then(|(_, _, on)| on.take());
        match on {
            Some(f) => {
                f(Response::Clicked);
                true
            }
            None => false,
        }
    }
}

#[cfg(all(feature = "system", target_os = "macos"))]
pub(crate) use bundled::listen;
#[cfg(all(feature = "system", target_os = "macos"))]
use bundled::{ask as system_ask, permission as system_permission};

#[cfg(not(all(feature = "system", target_os = "macos")))]
async fn system_permission() -> Permission {
    Permission::Granted
}

#[cfg(not(all(feature = "system", target_os = "macos")))]
async fn system_ask() -> Permission {
    Permission::Granted
}

/// A bundled app's notifications on macOS, through `UNUserNotificationCenter`.
/// It throws for an app that isn't bundled, whose go the old way.
#[cfg(all(feature = "system", target_os = "macos"))]
mod bundled {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, OnceLock};

    use mac_usernotifications::{Action, AuthorizationStatus, Notification};
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{define_class, msg_send, AnyThread, DefinedClass};
    use objc2_foundation::{NSObject, NSObjectProtocol, NSUUID};
    use objc2_user_notifications::{
        UNNotification, UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
        UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };

    use super::{Button, OnResponse, Permission, Response, Shown, MAX_WAITING};

    /// One question at a time: the next to ask gets the answer to the first.
    static ASKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The question is up. Until it's answered macOS says "denied", not
    /// "undecided".
    static UP: AtomicBool = AtomicBool::new(false);

    /// Takes it down again, also when the one who asked stops waiting.
    struct Up;

    impl Up {
        fn put() -> Self {
            UP.store(true, Ordering::SeqCst);
            Self
        }
    }

    impl Drop for Up {
        fn drop(&mut self) {
            UP.store(false, Ordering::SeqCst);
        }
    }

    pub(super) fn is_bundled() -> bool {
        let bundle = objc2_foundation::NSBundle::mainBundle();
        bundle.bundlePath().to_string().ends_with(".app") && bundle.bundleIdentifier().is_some()
    }

    pub(super) async fn permission() -> Permission {
        if !is_bundled() {
            return Permission::Granted;
        }
        if UP.load(Ordering::SeqCst) {
            return Permission::Undecided;
        }
        match mac_usernotifications::get_notification_settings().await {
            Ok(settings) => match settings.authorization_status {
                AuthorizationStatus::NotDetermined => Permission::Undecided,
                AuthorizationStatus::Denied => Permission::Denied,
                _ => Permission::Granted,
            },
            Err(_) => Permission::Undecided,
        }
    }

    pub(super) async fn ask() -> Permission {
        let _one = ASKING.lock().await;
        let standing = permission().await;
        if standing != Permission::Undecided {
            return standing;
        }
        let _up = Up::put();
        match mac_usernotifications::request_auth().await {
            Ok(true) => Permission::Granted,
            Ok(false) => Permission::Denied,
            Err(e) => {
                // It doesn't ask for an app in a temporary folder, for one.
                crate::warn!(target: "elyra::notifications", "couldn't ask to show notifications: {e}");
                Permission::Undecided
            }
        }
    }

    /// What the id of a notification that says what it's about starts with.
    /// The id is what macOS keeps when the app quits.
    const ABOUT: &str = "elyra-about:";

    fn id_about(about: &str) -> String {
        format!("{ABOUT}{}:{about}", NSUUID::new().UUIDString())
    }

    pub(super) fn about_in(id: &str) -> Option<&str> {
        id.strip_prefix(ABOUT)?.split_once(':').map(|(_, a)| a)
    }

    type Delegate = ProtocolObject<dyn UNUserNotificationCenterDelegate>;

    /// `mac-usernotifications`' own delegate, which gets everything else.
    struct Rest(Retained<Delegate>);

    // SAFETY: the library makes it on a thread of its own, for macOS to call
    // on the main one; what it holds is behind a lock.
    unsafe impl Send for Rest {}
    unsafe impl Sync for Rest {}

    struct Hears {
        on_about: Box<dyn Fn(String) + Send + Sync>,
        /// Not there until the library has put it up.
        rest: OnceLock<Rest>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and there's no
        // `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "ElyraNotificationDelegate"]
        #[ivars = Hears]
        struct Listener;

        unsafe impl NSObjectProtocol for Listener {}

        unsafe impl UNUserNotificationCenterDelegate for Listener {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                center: &UNUserNotificationCenter,
                notification: &UNNotification,
                done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                match self.ivars().rest.get() {
                    Some(Rest(rest)) => rest
                        .userNotificationCenter_willPresentNotification_withCompletionHandler(
                            center,
                            notification,
                            done,
                        ),
                    // As the library does: shown also with the app in front.
                    None => done.call((UNNotificationPresentationOptions::Banner
                        | UNNotificationPresentationOptions::Sound,)),
                }
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &block2::DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                let Some(about) = about_in(&id) else {
                    match self.ivars().rest.get() {
                        Some(Rest(rest)) => rest
                            .userNotificationCenter_didReceiveNotificationResponse_withCompletionHandler(
                                center, response, done,
                            ),
                        None => done.call(()),
                    }
                    return;
                };
                // SAFETY: a constant of the framework's.
                if *response.actionIdentifier() == *unsafe { UNNotificationDefaultActionIdentifier }
                {
                    (self.ivars().on_about)(about.to_string());
                }
                done.call(());
            }
        }
    );

    /// Hear the clicks on notifications that say what they're about. Before
    /// the event loop runs: macOS hands over the click that started the app
    /// while it finishes launching, and only to a delegate that's there.
    pub(crate) fn listen(on_about: impl Fn(String) + Send + Sync + 'static) {
        static LISTENER: OnceLock<Retained<Listener>> = OnceLock::new();
        if !is_bundled() {
            return;
        }
        let listener = LISTENER.get_or_init(|| {
            let listener = Listener::alloc().set_ivars(Hears {
                on_about: Box::new(on_about),
                rest: OnceLock::new(),
            });
            // SAFETY: NSObject's `init`.
            unsafe { msg_send![super(listener), init] }
        });
        listener.put_up();

        // The library puts its own up, in place of ours, with the first thing
        // it's asked. Have that done now, and take the place back. It's quick,
        // but macOS is slow now and then, and the app doesn't wait for it.
        let (done, wait) = std::sync::mpsc::channel();
        let _ = on_a_thread(async move {
            tokio::spawn(mac_usernotifications::get_notification_settings());
            for _ in 0..10_000 {
                if listener.take_back() {
                    let _ = done.send(());
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            crate::warn!(target: "elyra::notifications", "a click on a notification may not be heard");
        });
        let _ = wait.recv_timeout(std::time::Duration::from_millis(500));
    }

    impl Listener {
        fn put_up(&self) {
            UNUserNotificationCenter::currentNotificationCenter()
                .setDelegate(Some(ProtocolObject::from_ref(self)));
        }

        /// Put this one up again, before the library's own. `false` when the
        /// library hasn't put that up yet.
        fn take_back(&self) -> bool {
            let ours: &Delegate = ProtocolObject::from_ref(self);
            match UNUserNotificationCenter::currentNotificationCenter().delegate() {
                Some(theirs) if !std::ptr::eq(&*theirs, ours) => {
                    let _ = self.ivars().rest.set(Rest(theirs));
                    self.put_up();
                    true
                }
                _ => false,
            }
        }
    }

    pub(super) fn show_about(shown: Shown, about: &str) -> Result<(), String> {
        let id = id_about(about);
        on_a_thread(async move {
            if let Some(n) = when_allowed(&shown).await {
                send(n.id(&id)).await;
            }
        })
    }

    /// Show one on a thread of its own: at once if the user has said yes, when
    /// they do if they haven't answered, and not at all if they've said no.
    pub(super) fn show(
        shown: Shown,
        buttons: Vec<Button>,
        on: Option<OnResponse>,
        waiting: Arc<AtomicUsize>,
    ) -> Result<(), String> {
        on_a_thread(show_when_allowed(shown, buttons, on, waiting))
    }

    fn on_a_thread(
        show: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Result<(), String> {
        let run = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .map_err(|e| e.to_string())?;
        std::thread::Builder::new()
            .name("elyra-notification".into())
            .spawn(move || run.block_on(show))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// `shown`, when the user lets the app show it; `None` if they don't.
    async fn when_allowed(shown: &Shown) -> Option<Notification> {
        /// Those held until the user answers; more would come all at once.
        static HELD: AtomicUsize = AtomicUsize::new(0);
        let mut standing = permission().await;
        if standing == Permission::Undecided {
            if HELD.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
                standing = ask().await;
            }
            HELD.fetch_sub(1, Ordering::SeqCst);
        }
        if standing != Permission::Granted {
            crate::info!(target: "elyra::notifications", "a notification wasn't shown: the user hasn't allowed them");
            return None;
        }
        let mut n = Notification::new().title(&shown.title);
        if let Some(body) = &shown.body {
            n = n.message(body);
        }
        Some(n)
    }

    async fn send(n: Notification) -> Option<mac_usernotifications::NotificationHandle> {
        n.send()
            .await
            .map_err(|e| {
                crate::warn!(target: "elyra::notifications", "couldn't show a notification: {e}")
            })
            .ok()
    }

    async fn show_when_allowed(
        shown: Shown,
        buttons: Vec<Button>,
        on: Option<OnResponse>,
        waiting: Arc<AtomicUsize>,
    ) {
        let Some(mut n) = when_allowed(&shown).await else {
            return;
        };
        if on.is_some() {
            for b in &buttons {
                n = n.action(Action::button(&b.id, &b.label));
            }
        }
        let Some(sent) = send(n).await else { return };
        let Some(on) = on else { return };
        if waiting.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
            if let Ok(answer) = sent.response().await {
                if answer.is_default_action() {
                    on(Response::Clicked);
                } else if buttons.iter().any(|b| b.id == answer.action_identifier) {
                    on(Response::Pressed(answer.action_identifier));
                }
            }
        }
        waiting.fetch_sub(1, Ordering::SeqCst);
    }

    /// Say which app the notifications of one that isn't bundled are from.
    /// Not told, `mac-notification-sys` looks for an app named "use_default",
    /// and macOS asks the user where that is.
    pub(super) fn borrow_a_name() {
        static NAMED: std::sync::Once = std::sync::Once::new();
        NAMED.call_once(|| {
            let _ = notify_rust::set_application("com.apple.Finder");
        });
    }
}

#[cfg(feature = "system")]
fn system_show(
    shown: Shown,
    buttons: Vec<Button>,
    on_click: Option<OnResponse>,
    waiting: Arc<AtomicUsize>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if bundled::is_bundled() {
            return bundled::show(shown, buttons, on_click, waiting);
        }
        bundled::borrow_a_name();
    }
    deliver(shown, buttons, on_click, waiting)
}

#[cfg(feature = "system")]
fn deliver(
    shown: Shown,
    buttons: Vec<Button>,
    on_click: Option<OnResponse>,
    waiting: Arc<AtomicUsize>,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let mut n = notify_rust::Notification::new();
    n.summary(&shown.title);
    if let Some(body) = &shown.body {
        n.body(body);
    }
    // Windows shows it as the app (RFC 0030), not as PowerShell.
    #[cfg(target_os = "windows")]
    if let Some(id) = crate::app_id::registered() {
        n.app_id(id);
    }
    // D-Bus reports a click on the body only when the notification offers
    // the "default" action.
    #[cfg(all(unix, not(target_os = "macos")))]
    if on_click.is_some() {
        n.action("default", "Open");
    }
    // The buttons (RFC 0103), where the OS has them; Windows' toasts need
    // an activator of their own for theirs, so there only the click.
    #[cfg(not(target_os = "windows"))]
    if on_click.is_some() {
        for b in &buttons {
            n.action(&b.id, &b.label);
        }
    }
    let wait = on_click.filter(|_| {
        if waiting.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
            true
        } else {
            waiting.fetch_sub(1, Ordering::SeqCst);
            false
        }
    });
    let Some(on_click) = wait else {
        // Nothing to wait for (or already waiting on enough): fire and forget.
        return n.show().map(|_| ()).map_err(|e| e.to_string());
    };
    // Showing may block until the user acts (macOS), and waiting does: a
    // thread of its own.
    std::thread::Builder::new()
        .name("elyra-notification".into())
        .spawn(move || {
            match n.show() {
                Ok(handle) => {
                    let _ = handle.wait_for_response(|response: &notify_rust::NotificationResponse| {
                        if let Some(answer) = answered(response, &buttons) {
                            on_click(answer);
                        }
                    });
                }
                Err(e) => {
                    crate::warn!(target: "elyra::notifications", "couldn't show a notification: {e}")
                }
            }
            waiting.fetch_sub(1, Ordering::SeqCst);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// What the OS's answer was: a click, a button (by its id, or by its label,
/// which is what macOS answers with), or nothing to act on.
#[cfg(feature = "system")]
fn answered(response: &notify_rust::NotificationResponse, buttons: &[Button]) -> Option<Response> {
    match response {
        notify_rust::NotificationResponse::Default => Some(Response::Clicked),
        notify_rust::NotificationResponse::Action(key) if key == "default" => {
            Some(Response::Clicked)
        }
        notify_rust::NotificationResponse::Action(key) => buttons
            .iter()
            .find(|b| &b.id == key || &b.label == key)
            .map(|b| Response::Pressed(b.id.clone())),
        _ => None,
    }
}

#[cfg(not(feature = "system"))]
fn system_show(
    _: Shown,
    _: Vec<Button>,
    _: Option<OnResponse>,
    _: Arc<AtomicUsize>,
) -> Result<(), String> {
    Err("notifications in the OS need the `system` feature".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_fake_records_and_clicks() {
        let notifier = Notifier::fake();
        let clicked = Arc::new(AtomicBool::new(false));
        let flag = clicked.clone();
        notifier
            .show(
                Shown {
                    title: "Paid".into(),
                    body: None,
                },
                Some(Box::new(move || flag.store(true, Ordering::SeqCst))),
            )
            .unwrap();
        assert_eq!(notifier.assert_shown(|s| s.title == "Paid").body, None);
        assert!(notifier.click(0));
        assert!(clicked.load(Ordering::SeqCst));
        assert!(!notifier.click(0), "once");
        assert!(!notifier.click(1), "no such one");
    }

    #[tokio::test]
    async fn a_fakes_user_says_yes_unless_they_have_said_no() {
        let notifier = Notifier::fake().with_permission(Permission::Undecided);
        assert_eq!(notifier.permission().await, Permission::Undecided);
        assert!(!notifier.asked());
        assert_eq!(notifier.ask().await, Permission::Granted);
        assert!(notifier.asked());
        assert_eq!(notifier.permission().await, Permission::Granted);

        let refused = Notifier::fake().with_permission(Permission::Denied);
        assert_eq!(refused.ask().await, Permission::Denied);
    }

    /// A test's binary has no bundle, and asking for one would throw.
    #[tokio::test]
    async fn an_app_without_a_bundle_isnt_asked_about() {
        let notifier = Notifier::system();
        assert_eq!(notifier.permission().await, Permission::Granted);
        assert_eq!(notifier.ask().await, Permission::Granted);
    }

    /// A click from before the page listens waits for it; a later one is sent.
    #[tokio::test]
    async fn a_click_says_what_the_notification_was_about() {
        let app = crate::testing::TestApp::new(crate::App::new().swap(Notifier::fake()));
        app.listen();
        let (ctx, notifier) = (app.ctx(), app.get::<Notifier>());
        let shown = Shown {
            title: "Paid".into(),
            body: None,
        };
        notifier
            .show_about(ctx, shown.clone(), "invoice:7")
            .unwrap();
        notifier
            .show_about(ctx, shown.clone(), "invoice:8")
            .unwrap();
        assert!(notifier.click(0));
        let clicks = app.get::<Clicks>();
        assert_eq!(clicks.take(), ["invoice:7"]);
        assert!(notifier.click(1));
        app.assert_emitted(CLICKED).await;
        assert!(clicks.take().is_empty());

        let long = "x".repeat(MAX_ABOUT + 1);
        assert!(notifier.show_about(ctx, shown, long).is_err());
    }

    #[cfg(all(feature = "system", target_os = "macos"))]
    #[test]
    fn what_its_about_is_read_from_its_id() {
        assert_eq!(bundled::about_in("elyra-about:0F-1A:a:b/ø"), Some("a:b/ø"));
        assert_eq!(bundled::about_in("0F-1A"), None);
    }

    #[test]
    #[should_panic(expected = "need a fake")]
    fn assertions_need_a_fake() {
        Notifier::system().assert_nothing_shown();
    }
}
