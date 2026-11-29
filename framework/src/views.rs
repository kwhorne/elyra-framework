//! A list's saved views (RFC 0076): kept on the server when the app has a
//! Laravel backend with the package's views routes (`Route::elyraViews()`),
//! the user's own on every machine they sign in on and the team's shared;
//! else in the settings store, as RFC 0070 kept them. The frontend asks the
//! shell's `/__views/{list,save,update,remove}` and never knows which.
//!
//! ```ignore
//! Backend::new("https://crm.example.com").views()
//! ```
//!
//! On a server, a list's last answer is kept in the settings store, which an
//! offline start reads; a write the server can't be reached for waits in the
//! outbox (RFC 0007) and the copy changes at once. The first time a list's
//! views are read from the server, the machine's own (RFC 0070's key) are
//! saved there, unshared, and the machine's key is deleted.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::store::Store;

/// The channel a change to a list's views reaches the windows on: `{ list }`.
pub const CHANNEL: &str = "elyra:views";

/// The event the package broadcasts on the user's channel when one of their
/// lists' views changed on another machine.
pub const CHANGED_EVENT: &str = "ElyraViewsChanged";

/// What a view keeps: RFC 0070's keys, and RFC 0074's group.
const KEYS: [&str; 6] = ["filters", "search", "sort", "direction", "group", "columns"];

/// A list's views, as the frontend reads them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewsList {
    /// Each view: its own keys, and `id`, `name`, `shared`, `mine`, `owner`
    /// and `editable`.
    pub data: Vec<Value>,
    /// Whether the user may share a view with the team.
    #[serde(default)]
    pub can_share: bool,
    /// Whether they're kept on a server (else on this machine).
    #[serde(default)]
    pub server: bool,
}

/// A change to a view: its name, what it asks, whether it's shared.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ViewChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared: Option<bool>,
}

/// Where RFC 0070 kept a list's views on this machine.
pub fn local_key(list: &str) -> String {
    format!("elyra-ui.table.{list}.views")
}

/// Where the server's answer for a list is kept, for an offline start.
pub fn cache_key(list: &str) -> String {
    format!("elyra-views.{list}")
}

/// A view's own keys, from whatever the frontend sent.
pub fn definition_of(view: &Value) -> Value {
    let mut out = Map::new();
    if let Value::Object(map) = view {
        for key in KEYS {
            if let Some(v) = map.get(key) {
                out.insert(key.to_owned(), v.clone());
            }
        }
    }
    Value::Object(out)
}

fn name_taken() -> crate::Error {
    let mut bag = crate::validation::ValidationErrors::new();
    bag.add("name", "A view of this list has that name.");
    bag.into()
}

fn blank_name() -> crate::Error {
    let mut bag = crate::validation::ValidationErrors::new();
    bag.add("name", "A view needs a name.");
    bag.into()
}

/// A view as the frontend reads it, from its name and its own keys.
fn as_read(id: &str, name: &str, definition: &Value, shared: bool) -> Value {
    let mut view = match definition_of(definition) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    view.insert("id".into(), Value::String(id.to_owned()));
    view.insert("name".into(), Value::String(name.to_owned()));
    view.insert("shared".into(), Value::Bool(shared));
    view.insert("mine".into(), Value::Bool(true));
    view.insert("owner".into(), Value::Null);
    view.insert("editable".into(), Value::Bool(true));
    Value::Object(view)
}

/// The views on this machine, as RFC 0070 kept them: `[{ name, … }]`.
pub mod local {
    use super::*;

    fn kept(store: &Store, list: &str) -> Vec<Value> {
        match store.get(&local_key(list)) {
            Some(Value::Array(items)) => items
                .into_iter()
                .filter(|v| {
                    v.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| !n.trim().is_empty())
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn keep(store: &Store, list: &str, views: &[Value]) {
        store.set(local_key(list), Value::Array(views.to_vec()));
    }

    fn name_of(view: &Value) -> &str {
        view.get("name").and_then(Value::as_str).unwrap_or_default()
    }

    /// A list's views on this machine; a view's id is its name.
    pub fn list(store: &Store, list: &str) -> ViewsList {
        ViewsList {
            data: kept(store, list)
                .iter()
                .map(|v| as_read(name_of(v), name_of(v), v, false))
                .collect(),
            can_share: false,
            server: false,
        }
    }

    /// Save a new view; a name the list has is refused.
    pub fn save(store: &Store, list: &str, name: &str, definition: &Value) -> crate::Result<Value> {
        let name = name.trim();
        if name.is_empty() {
            return Err(blank_name());
        }
        let mut views = kept(store, list);
        if views.iter().any(|v| name_of(v) == name) {
            return Err(name_taken());
        }
        let mut view = match definition_of(definition) {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        view.insert("name".into(), Value::String(name.to_owned()));
        views.push(Value::Object(view));
        keep(store, list, &views);
        Ok(as_read(name, name, definition, false))
    }

    /// Rename a view, or save what it asks again.
    pub fn update(
        store: &Store,
        list: &str,
        id: &str,
        change: &ViewChange,
    ) -> crate::Result<Value> {
        let mut views = kept(store, list);
        let Some(at) = views.iter().position(|v| name_of(v) == id) else {
            return Err(crate::Error::with_kind("not-found", "That view is gone."));
        };
        let name = match &change.name {
            Some(n) if n.trim().is_empty() => return Err(blank_name()),
            Some(n) => n.trim().to_owned(),
            None => id.to_owned(),
        };
        if name != id && views.iter().any(|v| name_of(v) == name) {
            return Err(name_taken());
        }
        let definition = change
            .definition
            .clone()
            .unwrap_or_else(|| views[at].clone());
        let mut view = match definition_of(&definition) {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        view.insert("name".into(), Value::String(name.clone()));
        views[at] = Value::Object(view);
        keep(store, list, &views);
        Ok(as_read(&name, &name, &definition, false))
    }

    /// Delete a view.
    pub fn remove(store: &Store, list: &str, id: &str) {
        let views: Vec<Value> = kept(store, list)
            .into_iter()
            .filter(|v| name_of(v) != id)
            .collect();
        keep(store, list, &views);
    }
}

#[cfg(feature = "backend")]
pub use server::Views;

#[cfg(feature = "backend")]
mod server {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Arc;

    use serde_json::{json, Value};

    use super::{as_read, cache_key, definition_of, local, local_key, ViewChange, ViewsList};
    use crate::backend::{Backend, BackendError};
    use crate::store::Store;

    struct Inner {
        backend: Backend,
        route: String,
        store: Option<Arc<Store>>,
        /// The server answered `404`: it hasn't the routes, so the views
        /// stay on the machine until the app restarts.
        absent: AtomicBool,
        /// Names a queued view's id until the server gives it one.
        queued: AtomicU64,
    }

    /// A list's saved views on the server (RFC 0076), else on the machine.
    #[derive(Clone)]
    pub struct Views {
        inner: Arc<Inner>,
    }

    impl Views {
        pub(crate) fn new(backend: Backend, route: String, store: Option<Arc<Store>>) -> Self {
            Self {
                inner: Arc::new(Inner {
                    backend,
                    route,
                    store,
                    absent: AtomicBool::new(false),
                    queued: AtomicU64::new(0),
                }),
            }
        }

        fn store(&self) -> crate::Result<&Store> {
            self.inner
                .store
                .as_deref()
                .ok_or_else(|| crate::Error::Command("the settings store is unavailable".into()))
        }

        fn on_machine(&self) -> bool {
            self.inner.absent.load(Ordering::Relaxed)
        }

        fn cached(&self, list: &str) -> Option<ViewsList> {
            let store = self.inner.store.as_deref()?;
            serde_json::from_value(store.get(&cache_key(list))?).ok()
        }

        fn cache(&self, list: &str, views: &ViewsList) {
            if let (Some(store), Ok(value)) = (&self.inner.store, serde_json::to_value(views)) {
                store.set(cache_key(list), value);
            }
        }

        /// Change the cached copy of a list, as a write the server will see.
        fn patch(&self, list: &str, change: impl FnOnce(&mut Vec<Value>)) {
            let mut views = self.cached(list).unwrap_or(ViewsList {
                server: true,
                ..Default::default()
            });
            change(&mut views.data);
            self.cache(list, &views);
        }

        async fn fetch(&self, list: &str) -> Result<ViewsList, BackendError> {
            let mut views: ViewsList = self
                .inner
                .backend
                .get(&self.inner.route)
                .query(&json!({ "list": list }))
                .json()
                .await?;
            views.server = true;
            Ok(views)
        }

        /// A list's views: the server's, else (offline) the last copy; on a
        /// server without the routes, the machine's.
        pub async fn list(&self, list: &str) -> crate::Result<ViewsList> {
            if self.on_machine() {
                return Ok(local::list(self.store()?, list));
            }
            match self.fetch(list).await {
                Ok(views) => {
                    let views = self.move_from_machine(list, views).await;
                    self.cache(list, &views);
                    Ok(views)
                }
                Err(BackendError::NotFound) => {
                    self.inner.absent.store(true, Ordering::Relaxed);
                    Ok(local::list(self.store()?, list))
                }
                Err(e) => match self.cached(list) {
                    Some(views) => Ok(views),
                    None if matches!(e, BackendError::Unauthenticated | BackendError::NoServer) => {
                        Ok(local::list(self.store()?, list))
                    }
                    None => Err(e.into()),
                },
            }
        }

        /// The machine's views of a list, saved on the server once, unshared,
        /// a name the server has taken given a number; then the machine's
        /// key is deleted, and the list read again.
        async fn move_from_machine(&self, list: &str, views: ViewsList) -> ViewsList {
            let Some(store) = self.inner.store.as_deref() else {
                return views;
            };
            let mine = local::list(store, list).data;
            if mine.is_empty() {
                return views;
            }
            for view in &mine {
                let name = view.get("name").and_then(Value::as_str).unwrap_or_default();
                for n in 1..=9 {
                    let candidate = if n == 1 {
                        name.to_owned()
                    } else {
                        format!("{name} {n}")
                    };
                    match self.post(list, &candidate, view, false).await {
                        Err(BackendError::Validation(_)) => continue,
                        // Kept on the machine until the server takes them.
                        Err(_) => return views,
                        Ok(_) => break,
                    }
                }
            }
            store.delete(&local_key(list));
            self.fetch(list).await.unwrap_or(views)
        }

        async fn post(
            &self,
            list: &str,
            name: &str,
            definition: &Value,
            shared: bool,
        ) -> Result<Value, BackendError> {
            self.inner
                .backend
                .post(&self.inner.route)
                .queue_offline()
                .body(&json!({
                    "list": list,
                    "name": name,
                    "definition": definition_of(definition),
                    "shared": shared,
                }))
                .json()
                .await
        }

        /// Save a new view, shared with the team or not.
        pub async fn save(
            &self,
            list: &str,
            name: &str,
            definition: &Value,
            shared: bool,
        ) -> crate::Result<Value> {
            if self.on_machine() {
                return local::save(self.store()?, list, name, definition);
            }
            match self.post(list, name.trim(), definition, shared).await {
                Ok(view) => {
                    let saved = view.clone();
                    self.patch(list, move |all| all.push(saved));
                    Ok(view)
                }
                Err(BackendError::Queued(_)) => {
                    let n = self.inner.queued.fetch_add(1, Ordering::Relaxed);
                    let view = as_read(&format!("queued-{n}"), name.trim(), definition, shared);
                    let kept = view.clone();
                    self.patch(list, move |all| all.push(kept));
                    Ok(view)
                }
                // The server hasn't the routes: the machine's, from now on.
                Err(BackendError::NotFound) => {
                    self.inner.absent.store(true, Ordering::Relaxed);
                    local::save(self.store()?, list, name, definition)
                }
                Err(e) => Err(e.into()),
            }
        }

        /// Rename a view, save what it asks again, or share it.
        pub async fn update(
            &self,
            list: &str,
            id: &str,
            change: &ViewChange,
        ) -> crate::Result<Value> {
            if self.on_machine() {
                return local::update(self.store()?, list, id, change);
            }
            let mut body = serde_json::to_value(change).unwrap_or_default();
            if let Some(definition) = &change.definition {
                body["definition"] = definition_of(definition);
            }
            let answer: Result<Value, BackendError> = self
                .inner
                .backend
                .put(format!("{}/{id}", self.inner.route))
                .queue_offline()
                .body(&body)
                .json()
                .await;
            match answer {
                Ok(view) => {
                    let (id, saved) = (id.to_owned(), view.clone());
                    self.patch(list, move |all| {
                        for v in all.iter_mut() {
                            if v.get("id").and_then(Value::as_str) == Some(id.as_str()) {
                                *v = saved.clone();
                            }
                        }
                    });
                    Ok(view)
                }
                Err(BackendError::Queued(_)) => {
                    let id = id.to_owned();
                    let mut changed = Value::Null;
                    let change = change.clone();
                    self.patch(list, |all| {
                        for v in all.iter_mut() {
                            if v.get("id").and_then(Value::as_str) != Some(id.as_str()) {
                                continue;
                            }
                            let name = change.name.clone().unwrap_or_else(|| {
                                v.get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned()
                            });
                            let shared = change.shared.unwrap_or_else(|| {
                                v.get("shared").and_then(Value::as_bool).unwrap_or(false)
                            });
                            let definition = change.definition.clone().unwrap_or_else(|| v.clone());
                            *v = as_read(&id, &name, &definition, shared);
                            changed = v.clone();
                        }
                    });
                    Ok(changed)
                }
                Err(e) => Err(e.into()),
            }
        }

        /// Delete a view.
        pub async fn remove(&self, list: &str, id: &str) -> crate::Result<()> {
            if self.on_machine() {
                local::remove(self.store()?, list, id);
                return Ok(());
            }
            let answer = self
                .inner
                .backend
                .delete(format!("{}/{id}", self.inner.route))
                .queue_offline()
                .send()
                .await;
            match answer {
                Ok(_) | Err(BackendError::Queued(_)) => {
                    let id = id.to_owned();
                    self.patch(list, move |all| {
                        all.retain(|v| v.get("id").and_then(Value::as_str) != Some(id.as_str()))
                    });
                    Ok(())
                }
                Err(e) => Err(e.into()),
            }
        }

        /// Forget the copies kept for an offline start: another user's views
        /// aren't this one's.
        pub fn forget(&self) {
            if let Some(store) = &self.inner.store {
                for key in store.all().keys() {
                    if key.starts_with("elyra-views.") {
                        store.delete(key);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn on_the_machine_as_rfc_0070_kept_them() {
        let store = Store::fake();
        store.set(
            local_key("invoices"),
            json!([{ "name": "Overdue", "filters": { "status": ["overdue"] } }]),
        );
        let views = local::list(&store, "invoices");
        assert_eq!(views.data[0]["id"], "Overdue");
        assert_eq!(views.data[0]["filters"]["status"][0], "overdue");
        assert_eq!(
            (views.data[0]["mine"].as_bool(), views.server),
            (Some(true), false)
        );

        let saved = local::save(
            &store,
            "invoices",
            " Large ",
            &json!({ "sort": "amount", "bogus": 1 }),
        )
        .unwrap();
        assert_eq!(
            (saved["name"].as_str(), saved.get("bogus")),
            (Some("Large"), None)
        );
        assert!(local::save(&store, "invoices", "Large", &json!({})).is_err());

        let renamed = local::update(
            &store,
            "invoices",
            "Large",
            &ViewChange {
                name: Some("Big".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (renamed["id"].as_str(), renamed["sort"].as_str()),
            (Some("Big"), Some("amount"))
        );
        assert!(local::update(
            &store,
            "invoices",
            "Big",
            &ViewChange {
                name: Some("Overdue".into()),
                ..Default::default()
            }
        )
        .is_err());

        local::remove(&store, "invoices", "Overdue");
        // Kept as RFC 0070 keeps them: `[{ name, … }]`.
        assert_eq!(
            store.get(&local_key("invoices")).unwrap(),
            json!([{ "name": "Big", "sort": "amount" }])
        );
    }
}
