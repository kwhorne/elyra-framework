# Models

`#[derive(Model)]` is Elyra's Eloquent — a thin Active-Record layer over the
[`Database`](database.md) pool (not a second ORM engine). Feature-gated behind
`database`.

```rust
use elyra::Model;

#[derive(Model, serde::Serialize, serde::Deserialize, specta::Type)]
#[model(table = "todos", timestamps)]
struct Todo {
    #[model(id)] id: i64,
    title: String,
    done: bool,                          // <-> INTEGER 0/1 column
    #[model(column = "body")] text: String,
    created_at: i64,
    updated_at: i64,
}
```

Because models are plain structs, a command returning `Vec<Todo>` becomes
`Promise<Todo[]>` through [codegen](codegen.md).

## Generated methods

```rust
Todo::all(&db).await?;                        // Vec<Todo>
Todo::find(&db, 1).await?;                     // Option<Todo>

let mut t = Todo { id: 0, title: "milk".into(), done: false, text: "".into(),
                   created_at: 0, updated_at: 0 };
t.insert(&db).await?;                          // sets t.id (+ timestamps)
t.done = true;
t.save(&db).await?;                            // insert-if-new (id == 0) else update
t.update(&db).await?;                          // UPDATE ... WHERE id = ?
t.delete(&db).await?;                          // DELETE ... WHERE id = ?
```

- `insert` sets the primary key from the database (`RETURNING` on sqlite/postgres,
  `last_insert_id()` on MySQL).
- `save` inserts when `id == 0`, otherwise updates.
- `all` and `find` go through the query builder, so they respect
  [soft deletes](#soft-deletes) and [global scopes](#global-scopes) like every
  other read.

## Query builder

```rust
Todo::query()
    .where_eq("done", false)
    .where_gt("id", 10)
    .where_in("id", [1, 2, 3])
    .order_by("id")            // or .order_by_desc("id")
    .limit(50)
    .get(&db).await?;          // Vec<Todo>

Todo::query().where_eq("title", "milk").first(&db).await?;   // Option<Todo>
```

Comparisons: `where_eq`, `where_ne`, `where_lt`, `where_gt`, `where_lte`,
`where_gte`, plus `where_in`. Values implement `Into<Value>` (`i64`, `i32`,
`i16`, `bool`, `f64`, `f32`, `&str`, `String`, `&String`, and `Option<T>` of any
of them — `None` binds as `NULL`).

Placeholders are rendered per driver; **column identifiers are validated** (they
can't be bound), so `where_eq("a; DROP TABLE", ..)` is rejected, not executed.
An empty `where_in([])` matches nothing.

## Attributes

| Attribute | On | Meaning |
|---|---|---|
| `#[model(table = "..")]` | struct | Table name (default: lowercased struct name) |
| `#[model(timestamps)]` | struct | Auto-manage `created_at` / `updated_at` (unix seconds) |
| `#[model(soft_deletes)]` | struct | Hide rows whose `deleted_at` is set ([soft deletes](#soft-deletes)) |
| `#[model(global_scope = path)]` | struct | Constrain every query ([global scopes](#global-scopes)); repeatable |
| `#[model(id)]` | field | Mark the primary key (default: a field/column named `id`) |
| `#[model(column = "..")]` | field | Map the field to a differently-named column |
| `#[model(cast = "json" \| "text" \| Path)]` | field | Store a non-scalar type ([casts](#casts)) |
| `#[model(has_many(T, fk="..", as=".."))]` | struct | Relation (accessor + `load_*` map) |
| `#[model(has_one(T, fk="..", as=".."))]` | struct | Relation (accessor + `load_*` map) |
| `#[model(belongs_to(T, fk="..", as=".."))]` | struct | Relation (accessor + `load_*` map) |
| `#[model(belongs_to_many(T, pivot="..", fk="..", related_fk="..", as=".."))]` | struct | [Many-to-many](#many-to-many-belongs_to_many) through a pivot |
| `#[model(belongs_to_many(T, using = P, fk="..", related_fk="..", as=".."))]` | struct | Many-to-many with the pivot's own model ([pivot columns](#pivot-columns)) |
| `#[model(has_many(T, fk=".."))]` | field | Relation hydrated into the field (`with_*`) |
| `#[model(has_one(T, fk=".."))]` | field | Relation hydrated into the field (`with_*`) |
| `#[model(belongs_to(T, fk=".."))]` | field | Relation hydrated into the field (`with_*`) |
| `#[model(belongs_to_many(T, pivot="..", fk="..", related_fk=".."))]` | field | Many-to-many hydrated into the field (`with_*`) |

**Unknown options are compile errors**, and table/column names must be bare SQL
identifiers. The derive used to ignore what it didn't recognise — a misspelt
`global_scope` would have compiled into a model that silently leaked across
tenants.

## Relations

```rust
#[derive(Model)]
#[model(table = "users", has_many(Post, fk = "user_id", as = "posts"))]
struct User { id: i64, name: String }

#[derive(Model)]
#[model(table = "posts", belongs_to(User, fk = "user_id"))]
struct Post { id: i64, user_id: i64, title: String }

let posts = user.posts(&db).await?;        // has_many -> Vec<Post>
let owner = post.user(&db).await?;         // belongs_to -> Option<User>
```

- `has_many` → `Vec<T>`; `has_one` → `Option<T>`; `belongs_to` → `Option<T>`.
- `fk` and `as` (the method name) are optional; defaults are derived from the
  type names (`{type}_id`, pluralized/singular lowercase name). Multi-word type
  names need explicit `fk`/`as`.
- A **nullable foreign key** (`user_id: Option<i64>`) is `Ok(None)` from
  `belongs_to` when it's `NULL`, and left out of `load_*`.
- A `belongs_to`'s `fk` must be one of the model's own columns (a compile
  error otherwise).

### On any key

The parent's key needn't be an `i64`: a `String` key, or a
[composite key](#composite-keys), works the same way
([RFC 0047](proposals/0047-relations-on-any-key.md)). For a key of more than
one column, `fk` is a tuple naming a column per key column, in the key's
order:

```rust
#[derive(Model)]
#[model(table = "teams", has_many(Member, fk = "team_code", as = "members"))]
struct Team { #[model(id)] code: String, name: String }

#[derive(Model)]
#[model(table = "members", belongs_to(Team, fk = "team_code"))]
struct Member { id: i64, team_code: String, name: String }

#[derive(Model)]
#[model(table = "order_lines", has_many(LineNote, fk = ("order_id", "line_no"), as = "notes"))]
struct OrderLine { #[model(id)] order_id: i64, #[model(id)] line_no: i64, qty: i64 }

#[derive(Model)]
#[model(table = "line_notes", belongs_to(OrderLine, fk = ("order_id", "line_no"), as = "line"))]
struct LineNote { id: i64, order_id: i64, line_no: i64, body: String }

team.members(&db).await?;                                  // Vec<Member>
member.team(&db).await?;                                   // Option<Team>
let by_line = OrderLine::load_notes(&db, &lines).await?;   // HashMap<(i64, i64), Vec<LineNote>>
let notes = &by_line[&line.key()];
note.line(&db).await?;                                     // Option<OrderLine>
```

- **`load_*` maps are keyed by the parent's key type**, `Model::Key`:
  `HashMap<i64, _>` for an `i64` key (as always), `HashMap<String, _>`,
  `HashMap<(i64, i64), _>`. `Model::key(&self)` gives a row's key to look it
  up with.
- **A composite parent has no default `fk`**: `has_many` and `has_one` from
  it need the tuple, with as many columns as its key (a compile error
  otherwise). A `belongs_to` with an `fk` of the wrong width is an error that
  says so.
- **Eager loading over more than one column** is a row-value `IN`,
  `(order_id, line_no) IN ((?, ?), …)`, on SQLite, MySQL and Postgres alike.
  Every eager load runs one query per 1000 parents.
- **`load_*` and `with_*` need a key they can read back**: `i64`, `i32`,
  `String` or `bool`, or a tuple of two to four of them (`KeyFromRow`). The
  lazy accessors work with any key.
- `belongs_to_many` still needs an `i64` key on both sides: its pivot holds
  integers.

### Eager loading

Relation accessors (`user.posts(&db)`) are lazy — one query each, so calling them
in a loop is N+1. For a batch of parents, each relation also generates a
`load_<name>` method that runs **one** query and returns a `HashMap` for joining:

```rust
let users = User::all(&db).await?;

// has_many: keyed by the parent's key -> Vec<child>
let by_user = User::load_posts(&db, &users).await?;   // HashMap<i64, Vec<Post>>
for user in &users {
    let posts = by_user.get(&user.id).cloned().unwrap_or_default();
}

// belongs_to: keyed by the owner's key -> owner
let posts = Post::all(&db).await?;
let owners = Post::load_user(&db, &posts).await?;      // HashMap<i64, User>
let owner = owners.get(&posts[0].user_id);
```

`has_one` generates `load_<name>` returning `HashMap<i64, T>` (first child per
parent). Under the hood these use `where_in` + grouping (`where_in_rows` for
a key of more than one column); you can also drop to the primitive directly:

```rust
let posts = Post::query().where_in("user_id", ids).get(&db).await?;
let notes = LineNote::query()
    .where_in_rows(&["order_id", "line_no"], [vec![42.into(), 3.into()]])
    .get(&db)
    .await?;
```

### Auto-hydration (relation fields)

Instead of joining a `HashMap` yourself, declare the relation **on a field** and
let the data hydrate straight into the struct. The field is not a column (it is
skipped by `COLUMNS`, `insert`, and `from_row`, and defaults to empty):

```rust
#[derive(Model, Debug)]
#[model(table = "authors")]
struct Author {
    id: i64,
    name: String,
    #[model(has_many(Book, fk = "author_id"))]
    books: Vec<Book>,          // filled by `with_books`, empty otherwise
}

#[derive(Model, Debug, Clone)] // belongs_to targets must be `Clone`
#[model(table = "books")]
struct Book {
    id: i64,
    author_id: i64,
    title: String,
    #[model(belongs_to(Author, fk = "author_id"))]
    author: Option<Author>,
}
```

Each relation field generates a `with_<field>` batch hydrator that runs **one**
query and assigns the result into every element:

```rust
let mut authors = Author::all(&db).await?;
Author::with_books(&db, &mut authors).await?;   // authors[i].books now populated

let mut books = Book::all(&db).await?;
Book::with_author(&db, &mut books).await?;      // books[i].author == Some(..)
```

- `has_many` → `Vec<T>`, `has_one` / `belongs_to` → `Option<T>`.
- `fk` defaults as for struct-level relations (`{self}_id`, or `{target}_id` for
  `belongs_to`).
- `belongs_to` clones the shared owner into each child, so the target type must
  derive `Clone`.

### Many-to-many (`belongs_to_many`)

```rust
#[derive(Model)]
#[model(table = "users", belongs_to_many(Role))]
struct User { id: i64, name: String }

#[derive(Model)]
#[model(table = "roles")]
struct Role { id: i64, name: String }
```

The pivot follows Laravel's conventions unless overridden: the two model names in
alphabetical order (`role_user`), `user_id` pointing at the declaring model and
`role_id` at the other. Override with `pivot = ".."`, `fk = ".."`,
`related_fk = ".."`; name the methods with `as = ".."` (default: `roles`).

```rust
user.roles(&db).await?;                                  // Vec<Role>
user.roles_query().where_like("name", "a%").paginate(&db, 1, 20).await?;

user.attach_roles(&db, [admin.id, editor.id]).await?;    // rows inserted
user.detach_roles(&db, [editor.id]).await?;
user.detach_all_roles(&db).await?;

let changes = user.sync_roles(&db, ids).await?;          // exactly these, in one transaction
changes.attached; changes.detached;                      // what actually changed
user.sync_roles_without_detaching(&db, [viewer.id]).await?;  // the idempotent attach

let by_user = User::load_roles(&db, &users).await?;      // HashMap<i64, Vec<Role>>, one query
```

- **`attach` of an already-attached id is an error**, as in Laravel, when the
  pivot's primary key covers both columns (it should). Duplicates *within one
  call* are collapsed. Use `sync_roles_without_detaching` for "make sure these
  are attached".
- **Eager loading is one query:** the pivot's parent key is selected alongside
  the related columns, so each row already says which parent it belongs to. The
  related model therefore doesn't need `Clone`, even when parents share a row.
- On a field (`#[model(belongs_to_many(Role, pivot = "role_user", fk = "user_id"))]
  roles: Vec<Role>`), `with_roles` hydrates the field, and the write methods are
  named by the field.
- Both keys are `i64`; a model with another primary-key type can't declare the
  relation (compile error). For pivot columns beyond the two keys, see
  [Pivot columns](#pivot-columns).

A pivot migration:

```rust
Schema::create("role_user", |t| {
    t.foreign_id("role_id", "roles").on_delete_cascade();
    t.foreign_id("user_id", "users").on_delete_cascade();
    t.primary(&["role_id", "user_id"]);
})
```

### Pivot columns

A pivot that says more than its two keys (who granted a role, when it
expires, the quantity in a cart) is a model of its own: the two keys are
its [composite key](#composite-keys), and the relation names it with
`using` ([RFC 0046](proposals/0046-pivot-columns.md)). Laravel's
`withPivot` and `withTimestamps`, typed:

```rust
#[derive(Model, Default)]
#[model(table = "role_user", timestamps)]
struct RoleUser {
    #[model(id)]
    user_id: i64,
    #[model(id)]
    role_id: i64,
    granted_by: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

#[derive(Model)]
#[model(table = "users", belongs_to_many(Role, using = RoleUser))]
struct User { id: i64, name: String }

let roles: Vec<(Role, RoleUser)> = user.roles_with_pivot(&db).await?;
let by_user = User::load_roles_with_pivot(&db, &users).await?;  // HashMap<i64, Vec<(Role, RoleUser)>>

let grant = RoleUser { granted_by: Some(me.id), ..RoleUser::default() };
user.attach_roles_with(&db, [(admin.id, grant)]).await?;         // the keys come from the relation
user.update_role_pivot(&db, admin.id, |p| p.granted_by = None).await?;  // false if not attached
let changes = user.sync_roles_with(&db, [(admin.id, RoleUser::default())]).await?;
changes.updated;                                                 // attached rows whose data changed

// Narrowing on a pivot column: the relation's query already joins it.
user.roles_query().where_eq("role_user.granted_by", me.id).get(&db).await?;
```

- **The pivot table is the model's** (`RoleUser::TABLE`), so `pivot = ".."`
  beside `using` is a compile error; `fk` and `related_fk` keep their
  defaults and must both be among the model's key columns (an
  `Error::Query` naming the missing one if not).
- **The model implements `Default`** (a compile error at `using` if not):
  `attach_roles` and `sync_roles` by ids insert `RoleUser::default()` with
  the keys set, so timestamps and column defaults are filled. A plain
  two-column insert would fail on a `NOT NULL` timestamp.
- **Reading is two queries**: the related rows through the join, then the
  pivot rows, paired in memory. A related row without its pivot row (deleted
  in between) is left out.
- **`sync_*_with` updates only what differs**: the database compares each
  column other than the keys and the timestamps (null-safe), so an
  unchanged row isn't written and `updated_at` stays. Writes with rows run
  in one transaction.
- **`update_<one>_pivot`** is named by the relation without its trailing
  `s` (`roles` → `update_role_pivot`, `members` → `update_member_pivot`).
  The keys stay the relation's, whatever the closure does to them.
- **The field form** hydrates a `Vec<(Role, RoleUser)>` field with
  `with_roles`; a `Vec<Role>` field with `using` hydrates the related rows
  only. Both get the `_with` writers.
- The pivot model is an ordinary model too: `RoleUser::find(&db, (user.id,
  admin.id))`, `save`, `delete`, factories.

## Casts

The `Any` driver behind every model decodes SQL scalars only, so a `Vec<String>`,
a struct or an enum can't be a plain field. A cast bridges it — Laravel's
`$casts`:

```rust
#[derive(Model)]
struct Post {
    id: i64,
    #[model(cast = "json")] tags: Vec<String>,        // TEXT, JSON-encoded
    #[model(cast = "json")] meta: Option<Meta>,       // NULL <-> None
    #[model(cast = "text")] status: Status,           // TEXT, via Display / FromStr
    #[model(cast = Cents)]  price: Money,             // your own caster
}
```

| Cast | Field type | Column |
|---|---|---|
| `"json"` | any `Serialize + DeserializeOwned` | `TEXT` (`NULL` ⇄ `None`) |
| `"text"` | any `Display + FromStr` | `TEXT` |
| a path | whatever it implements `Cast<T>` for | whatever it encodes |

A custom cast is a marker type implementing
[`elyra::db::cast::Cast<T>`](https://docs.rs/elyra-db/latest/elyra_db/cast/trait.Cast.html):

```rust
use elyra::db::cast::Cast;
use elyra::db::sqlx::{any::AnyRow, Row};

struct Cents;
impl Cast<Money> for Cents {
    fn encode(v: &Money) -> elyra::db::Result<Value> { Ok(Value::Int(v.cents())) }
    fn decode(row: &AnyRow, col: &str) -> elyra::db::Result<Money> {
        Ok(Money::from_cents(row.try_get::<i64, _>(col)?))
    }
}
```

A value that won't decode (an unknown enum spelling, malformed JSON) is an error
naming the column, not a panic.

A `"json"` cast works with a `t.text()` column or a `t.json()` one (`JSONB` on
Postgres, `TEXT` elsewhere). On Postgres the value is converted in SQL both
ways, since the `Any` driver can't bind or decode `JSONB` itself. A `TEXT`
column keeps the JSON exactly as written; a `JSONB` one normalizes it (key
order, whitespace), and it reads back as the same value. A custom cast whose
column needs converting in SQL overrides `Cast::select` (how a `SELECT` reads
it) and `Cast::bind` (how a write binds it); both default to the column and
the placeholder as they are.

In a bulk `Query::update`, pass the encoded value yourself —
`("tags", Json::encode(&tags)?)` — into a `TEXT` column; the conversion above
applies to model writes and reads, not to values you bind by hand.

## Scopes

### Local scopes

A local scope is any `fn(Query<M>) -> Query<M>` — Laravel's `scopeActive`,
without the naming magic:

```rust
fn active(q: Query<User>) -> Query<User> { q.where_eq("active", true) }
fn admins(q: Query<User>) -> Query<User> { q.where_eq("role", "admin") }

User::query().scope(active).scope(admins).get(&db).await?;
```

`when` and `when_some` apply a clause only when there is something to filter on —
the shape a search form produces:

```rust
User::query()
    .when(filter.only_active, active)
    .when_some(filter.name, |q, name| q.where_like("name", format!("%{name}%")))
    .paginate(&db, filter.page, 25).await?;
```

### Global scopes

A global scope constrains **every** query for the model — `query()`, `find`,
`all`, counts, bulk `update` / `delete`, and relation queries *into* the model:

```rust
fn current_workspace(q: Query<Doc>) -> Query<Doc> {
    q.where_eq("workspace_id", workspace::current())
}

#[derive(Model)]
#[model(table = "docs", global_scope = current_workspace)]
struct Doc { id: i64, workspace_id: i64, title: String }

Doc::find(&db, id).await?;                                // None if it's another workspace's
Doc::query().without_global_scopes().count(&db).await?;   // an explicit, greppable opt-out
```

A scope is a plain function with no `Ctx`, so a runtime value like the current
workspace comes from state your app owns — an `AtomicI64` or `OnceLock` it sets
on sign-in, the same way Laravel's scopes read `auth()->user()`.

Only the scope's `where` constraints apply; ordering, limits or joins it sets are
ignored rather than silently changing every query. Soft deletes are independent —
`without_global_scopes` doesn't include trashed rows; `with_trashed` does.

## Factories

A factory is a recipe for a valid row — Laravel's `User::factory()`:

```rust
use elyra::Factory;

impl Factory for User {
    fn definition(n: u64) -> Self {
        User { id: 0, name: format!("User {n}"), email: format!("user{n}@example.test"), admin: false }
    }
}

let users = User::factory().count(3).create(&db).await?;              // inserted, ids set
let admin = User::factory().state(|u| u.admin = true).create_one(&db).await?;
let drafts = User::factory().count(10).make();                        // not inserted
User::factory().count(4).sequence(|u, i| u.admin = i == 0).create(&db).await?;

// Related rows: the child's factory, pointed at the parent.
Post::factory().count(5).state(move |p| p.user_id = admin.id).create(&db).await?;
```

`n` is unique for the life of the process — across models and builders — so it is
safe for columns with a unique constraint. States apply in the order they were
added, after the definition. Factories work in tests and in
[seeders](migrations.md) alike.

## `bool` columns

`bool` fields map to an **INTEGER `0/1`** column: bind `0/1`, decode `!= 0`.
This is portable across all three drivers — the `Any` driver can't read SQLite's
native `BOOLEAN` type, so models never use one. Declare such columns `INTEGER`
in your migration.

## Primary keys

The default is a single **`i64` autoincrement** column: the database assigns it
and `insert` reads it back (`RETURNING` on SQLite/Postgres, `last_insert_id` on
MySQL); `save()` treats `0` as unsaved.

A **non-`i64` single-column key** (e.g. `String`) is also supported — mark it
with `#[model(id)]`:

```rust
#[derive(Model)]
#[model(table = "settings")]
struct Setting {
    #[model(id)]
    key: String,   // app-supplied; included in INSERT, not read back
    value: String,
}

Setting { key: "theme".into(), value: "dark".into() }.insert(&db).await?;
let s = Setting::find(&db, "theme".to_string()).await?;
```

For an app-supplied key the value is inserted as-is (no key retrieval), and
`find` takes that key type. `save()` uses the type's `Default` as the "unsaved"
sentinel (`""` for `String`), so prefer explicit `insert` / `update` when the
key is always set. Relations to and from it work as for an `i64` key; see
[On any key](#on-any-key).

### Composite keys

A row named by more than one column: mark each with `#[model(id)]`
([RFC 0044](proposals/0044-composite-keys.md)). The key is a tuple of
those fields, in the order they're declared:

```rust
#[derive(Model)]
#[model(table = "order_lines", timestamps, belongs_to(Order, fk = "order_id"))]
struct OrderLine {
    #[model(id)]
    order_id: i64,
    #[model(id)]
    line_no: i64,
    product: String,
    qty: i64,
    created_at: i64,
    updated_at: i64,
}

let line = OrderLine::find(&db, (42, 3)).await?;
OrderLine::query().with_trashed().find(&db, (42, 3)).await?;
OrderLine::query().where_key((42, 3)).soft_delete(&db).await?;
```

- **The app supplies it**: `insert` writes every column as written, and
  nothing is read back, even for `i64` key columns.
- **`update` and `delete`** use every key column in their `WHERE`.
- **`save()` is an upsert on the key** (`INSERT … ON CONFLICT (…) DO UPDATE`
  on SQLite and Postgres, `ON DUPLICATE KEY UPDATE` on MySQL), since there's
  no "unsaved" value to tell. It needs the key's columns to be the table's
  primary key or a unique index (`t.primary(&["order_id", "line_no"])`).
  With `timestamps`, `created_at` is set when it's `0` and never overwritten
  in the row; `updated_at` always.
- **Relations from and to it work**, with `fk` as a tuple
  ([On any key](#on-any-key)); it can't be a side of `belongs_to_many`,
  whose pivot holds one `i64` per side (a compile error). At most four key
  columns.
- `Model::KEY` lists the key's columns (one for a single key), and
  `Model::Key` is its type. `Query::find` and `where_key` take anything
  `Into<Model::Key>`: `find(&db, 42)`, `find(&db, "theme")` and an `i32`
  for an `i64` key all work.

## Query builder

```rust
// Filtering
let users = User::query()
    .where_eq("active", true)
    .where_like("email", "%@example.com")
    .where_between("age", 18, 65)
    .where_not_null("verified_at")
    .or_where_eq(&[("role", "admin".into()), ("role", "owner".into())])
    .or_where_like(&["name", "email"], format!("%{term}%"))   // a search box: (name LIKE ? OR email LIKE ?)
    .where_contains("notes", "50% off")  // contains, ignoring case; `%` and `_` are themselves
    .order_by("name")
    .order_by_desc("created_at")        // chains: ORDER BY name ASC, created_at DESC
    .limit(20)
    .offset(40)
    .get(&db)
    .await?;

// A list's filters (RFC 0069): each `None` or empty one is no filter.
use elyra::db::filter::{Dates, Range};
let invoices = Invoice::query()
    .filter_options("status", Some(vec!["open", "overdue"]))       // IN (…)
    .filter_range("amount", Some(Range { min: Some(10_000.0), max: None }))
    .filter_dates("due", Some(Dates { from: Some("2026-11-01".into()), to: Some("2026-11-30".into()) }))
    .filter_text("customer", Some("ada".into()))                    // where_contains
    .get(&db)
    .await?;
// `to` is "before the next day": a time on 30 November is in.

// Aggregates (limit/offset are ignored, filters are not)
let total   = User::query().count(&db).await?;
let any     = User::query().where_eq("active", true).exists(&db).await?;
let sum     = Order::query().sum(&db, "total").await?;      // Option<f64>
let average = Order::query().avg(&db, "total").await?;
let oldest  = User::query().min(&db, "created_at").await?;  // Option<i64>

// Pagination
let page = User::query().order_by("id").paginate(&db, 2, 25).await?;
page.data;         // Vec<User>
page.total;        // matching rows
page.last_page;    // page count
page.has_more();   // bool
(page.from(), page.to());
// A command can return the page as-is: it's Serialize + specta::Type, and the
// frontend gets `Promise<Page<User>>` with a generic `Page<M>` in bindings.ts.

// Grouped (RFC 0074): ordered by the column first, then the query's order;
// `page.groups` has each group on the page with its count over every match,
// keyed by the value as text ("" for none), as a `Table` reads them. The
// column must be the model's (a key from the frontend, checked first).
let page = Invoice::query().order_by("due").paginate_grouped(&db, 1, 25, "customer").await?;
page.groups.unwrap()["Ada Lovelace"].count; // every invoice of hers, not the page's

// Joins (identifiers may be table-qualified)
let recent = Product::query()
    .join("orders", "orders.product_id", "products.id")
    .where_gte("orders.quantity", 2)
    .get(&db)
    .await?;

// Bulk writes
let updated = User::query()
    .where_eq("active", false)
    .update(&db, &[("active", true.into()), ("note", "reactivated".into())])
    .await?;
let removed = User::query().where_lt("age", 13).delete(&db).await?;

// Batching without loading everything at once
User::query().chunk(&db, 500, |batch| {
    for user in batch { /* … */ }
    Ok(())
}).await?;
```

## Soft deletes

```rust
#[derive(Model)]
#[model(table = "accounts", soft_deletes)]
struct Account {
    id: i64,
    email: String,
    deleted_at: Option<i64>,
}
```

`deleted_at` (unix seconds, nullable) makes every query skip trashed rows —
including `find` and `all`:

```rust
Account::query().count(&db).await?;                        // live rows only
Account::query().with_trashed().count(&db).await?;         // include trashed
Account::query().only_trashed().get(&db).await?;           // just the trashed

Account::query().where_eq("email", &email).soft_delete(&db).await?;  // set deleted_at
Account::query().where_eq("email", &email).restore(&db).await?;      // clear it
Account::query().where_eq("email", &email).delete(&db).await?;       // hard delete

Account::query().with_trashed().find(&db, id).await?;                // reach a trashed row by id
```

The instance method `account.delete(&db)` is a **hard** delete; soft-delete a
single row through the builder, as above.

Add the column with the [schema builder](migrations.md)'s `t.soft_deletes()`.

## History

`history` keeps who changed what, and when ([RFC 0089](proposals/0089-a-records-history.md)):
each create, update, delete and restore through the model layer is a line
in `_elyra_history`, made the first time one is written.

```rust
#[derive(Model)]
#[model(table = "invoices", timestamps, soft_deletes, history)]
struct Invoice {
    id: i64,
    number: String,
    status: String,
    #[model(no_history)]
    payment_token: String,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
}
```

- **A line:** the record, the action (`created`, `updated`, `deleted`,
  `restored`), the user, when, and each changed field as `[before,
  after]`. An update that changes nothing is no line.
- **Not in a line:** the timestamps, `deleted_at`, and the fields marked
  `#[model(no_history)]` (a password hash, a token).
- **The user** is the command's: a write inside a `#[command]` is by the
  signed-in user ([`Auth`](auth.md)), one outside (a job, a seeder) by the
  app, `user: null`. `history::acting(actor, fut)` says who for a write of
  your own.
- **Many rows at once:** a query's `update`, `delete`, `soft_delete` and
  `restore` write a line per row, all with one `batch` id and its
  `batch_size`: each record's history is whole on its own.
- A model with `history` needs a single key; a write through raw SQL isn't
  seen.

```rust
use elyra::db::history;

// A record's lines, newest first; `before` a line's id for the next page.
let lines = history::lines(&db, Invoice::TABLE, &id.to_string(), None, 25).await?;

// Kept until pruned: take away the lines older than a year.
history::prune(&db, 365 * 24 * 3600).await?;
```

[`<History>`](ui/history.md) shows them; `rata make:resource --history`
writes the attribute, `{plural}_history` and a *History* card on the
detail view ([Resources](resources.md#a-records-history)).

### Putting a value back

A change can be put back from the history ([RFC 0091](proposals/0091-a-value-put-back.md)):

```rust
// The line's fields (all, or the ones named) to their values from before it.
let done = Invoice::query().put_back(&db, id, line_id, &[]).await?;
done.put_back;          // ["status"]
done.skipped["amount"]; // Since { by: Some(Grace), at }: changed after the line, left as it is

// A batch: each row to its own value from before, under one new batch.
let many = Invoice::query().put_back_batch(&db, &batch_id).await?;
many.put_back;          // 338
many.failed;            // { "812": "Grace changed it since." }
```

- Only an `updated` line of that record; another is an error.
- **A field changed after the line is skipped**, with who changed it and
  when: putting it back would undo their change unseen.
- The values are written as the record had them, through the query (its
  scopes apply), not through the update's validation, with `updated_at`.
- It's a change of its own: a line with `put_back` (the line it put
  back), by the command's user.



A line names its record ([RFC 0090](proposals/0090-the-apps-activity.md)):
its `title` is the record's `name`, `title` or `number` field when it was
written, or the field `title = ".."` says, so a deleted record still
reads by name.

```rust
#[model(table = "invoices", history, title = "reference")]
```

```rust
// Every model's lines the user may see, newest first: a batch as one line.
let filter = history::ActivityFilter {
    models: vec!["invoices".into(), "customers".into()],
    user: Some(ada_id),
    actions: vec!["deleted".into()],
    since: Some(last_week),
    until: None,
};
let lines = history::activity(&db, &filter, None, 25).await?;
let rows = history::batch(&db, &batch_id, None, 1000).await?; // a batch's lines
let people = history::users(&db, &filter.models).await?;      // who wrote them
```

`models` is the caller's to give: no models is no lines. Each line has
its `model` (the table), `record` and `title`.
`elyra::security::may(&ctx, "invoices.view")` says whether the page's
user may view a model, as a command that takes the ability would.
[`<Activity>`](ui/activity.md) shows them, and `rata make:activity`
writes the commands and a page ([Resources](resources.md#the-apps-activity)).

## Comments

A record's comments ([RFC 0092](proposals/0092-comments-on-a-record.md)):
the conversation beside its history, kept in `_elyra_comments`, made the
first time one is posted.

```rust
#[derive(Model)]
#[model(table = "invoices", timestamps, history, comments)]
struct Invoice { /* … */ }
```

```rust
use elyra::db::comments;

// By the command's user (as a history line is); `@[Grace](9)` mentions Grace.
// The record's title is kept with it, for the activity.
let title = comments::title_of(&invoice);
let c = comments::post(&db, Invoice::TABLE, &id.to_string(), title.as_deref(), "@[Grace](9), the address?").await?;
c.mentions;  // [Actor { id: Some("9"), name: "Grace" }]

// A record's, newest first; `before` a comment's id for the next page.
let page = comments::list(&db, Invoice::TABLE, &id.to_string(), None, 25).await?;

// Its author changes it, or anyone when `moderate`.
let moderate = elyra::security::may(&ctx, "comments.moderate");
comments::edit(&db, c.id, "the address and the phone?", moderate).await?;
comments::delete(&db, c.id, moderate).await?;
```

- **Plain text,** at most 10 000 characters, trimmed; an empty one is
  refused. A mention is `@[name](id)`, so it reads after a rename.
- **The author** is the command's signed-in user, or the app (`None`)
  outside one; the app's own comments are changed by the app.
- **Live:** a comment written re-runs the live queries that read them.
- **Across records** (RFC 0093): `comments::activity(&db, &filter,
  before, limit)` reads the comments of the models in an
  `ActivityFilter`, newest first, by author and time, for the app's
  [activity](ui/activity.md); `comments::authors(&db, &models)` who
  wrote them.
- **Locally, a mention notifies no one:** the person mentioned isn't on
  this machine. Over Laravel it does ([backend](backend.md#comments)).

[`<Comments>`](ui/comments.md) shows them; `rata make:resource
--comments` writes the attribute, the commands and a *Comments* card.

## Reminders

`reminders` in `#[model(...)]` lets a user set a reminder on a record
([RFC 0095](proposals/0095-a-reminder-on-a-record.md)): a time and a
note, the user's own, kept in `_elyra_reminders`, made the first time
one is set.

```rust
#[derive(Model)]
#[model(table = "invoices", timestamps, history, comments, reminders)]
struct Invoice { /* … */ }
```

```rust
use elyra::db::reminders;

// The command's user's own (as a history line is); `at` is unix seconds.
let title = reminders::title_of(&invoice);
let r = reminders::set(&db, Invoice::TABLE, &id.to_string(), title.as_deref(), at, "Call if not paid").await?;

reminders::of_record(&db, Invoice::TABLE, &id.to_string()).await?; // the open ones on it
reminders::mine(&db, false, 200).await?;                            // all the user's open ones
reminders::snooze(&db, r.id, later).await?;                         // told again then
reminders::done(&db, r.id).await?;
reminders::delete(&db, r.id).await?;
```

- **The user's own:** another user can't read or change it; outside a
  signed-in command, they're the app's own.
- **Told by the OS:** `.provider(elyra::RemindersProvider::new())` on the
  `App` looks once a minute (and once at start, for the ones due while
  it was closed) for reminders due and not told, shows each with the
  `Notifier` ("Reminder: 2041", the note below), and a click opens the
  record's page (`/{table}/{record}`, or `.path(|r| …)`'s).
- **Live:** a reminder written re-runs the live queries that read them.

[`<Remind>` and `<Reminders>`](ui/remind.md) show them; `rata
make:resource --remind` writes the attribute, the commands and the
header's button, and `rata make:reminders` the user's page.

## v1 assumptions

- A model with a [composite key](#composite-keys) can't be a relation's
  parent, and a pivot's own columns aren't on the models `belongs_to_many`
  returns (Laravel's `withPivot`); read and write them through the pivot's
  own composite-key model.
- `group_by`/`having`, `first_or_create`/`update_or_create`/`upsert`, polymorphic
  relations, `has_many_through`, model events/observers and accessors/mutators
  are not implemented yet.
- Column name equals field name unless overridden with `#[model(column)]`.
- SQLite is test-covered; MySQL/Postgres run in CI against real servers.

## Related

- [Database](database.md) · [Migrations](migrations.md) · [Codegen](codegen.md)
