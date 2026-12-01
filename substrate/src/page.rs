//! [`Page`]: one page of results and the numbers a UI needs to page through
//! them — the shape of Laravel's length-aware paginator, so the same type is
//! what Elyra's `Query::paginate` returns and what a Laravel API answers.

/// One page of results plus the paging metadata a UI needs.
//
// With the `serde` feature it serializes flat, as Laravel's `paginate()` does,
// and deserializes from either of Laravel's shapes: `paginate()`'s flat one, or
// an API Resource collection's `{ data, links, meta }`.
// `PartialEq` only: the totals are `f64` (RFC 0071).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Page<M> {
    /// The rows on this page.
    pub data: Vec<M>,
    /// Total matching rows (ignoring limit/offset).
    pub total: i64,
    pub per_page: i64,
    pub current_page: i64,
    pub last_page: i64,
    /// The list's totals by column, over every matching row (RFC 0071): what
    /// a Laravel list's `elyraList` answers with `totals`, and a `Table`'s
    /// foot shows. `None` (`null` in the JSON) when there are none.
    pub totals: Option<std::collections::BTreeMap<String, f64>>,
    /// A grouped list's groups on this page, each with its whole (RFC 0074):
    /// keyed by the group's value as text (`""` for none), so a `Table`'s
    /// header says a group's count and totals even when the page cuts it.
    /// `None` (`null`) when the list isn't grouped.
    pub groups: Option<std::collections::BTreeMap<String, Group>>,
    /// Each row's current approval, by the row's key as text (RFC 0098):
    /// what a Laravel list with an `approval` filter answers, so a list
    /// shows the state without asking per record. A row never asked, or
    /// withdrawn, isn't in it. `None` (`null`) when the list doesn't say.
    pub approvals: Option<std::collections::BTreeMap<String, RowApproval>>,
}

/// One group of a grouped list (RFC 0074): how many rows it has, and its
/// totals by column, over every matching row, not the page's.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Group {
    pub count: i64,
    #[cfg_attr(feature = "serde", serde(default))]
    pub totals: Option<std::collections::BTreeMap<String, f64>>,
}

/// A row's current approval on a list's page (RFC 0098): its state
/// (`waiting`, `approved` or `declined`), who it's asked of, and its step
/// (RFC 0101).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RowApproval {
    pub state: String,
    pub asked_of: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub asked_of_name: Option<String>,
    /// In steps (RFC 0101): which one waits or was decided, of how many.
    /// `None` from a server before them: one step.
    /// `i32`: a step's number is never wide, in the bindings either.
    #[cfg_attr(feature = "serde", serde(default))]
    pub step: Option<i32>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub steps: Option<i32>,
}

impl<M> Page<M> {
    /// A page without totals.
    pub fn new(data: Vec<M>, total: i64, per_page: i64, current_page: i64, last_page: i64) -> Self {
        Page {
            data,
            total,
            per_page,
            current_page,
            last_page,
            totals: None,
            groups: None,
            approvals: None,
        }
    }

    /// Whether another page follows.
    pub fn has_more(&self) -> bool {
        self.current_page < self.last_page
    }

    /// 1-based index of the first row on this page (0 when empty).
    pub fn from(&self) -> i64 {
        if self.data.is_empty() {
            0
        } else {
            (self.current_page - 1) * self.per_page + 1
        }
    }

    /// 1-based index of the last row on this page (0 when empty).
    pub fn to(&self) -> i64 {
        if self.data.is_empty() {
            0
        } else {
            self.from() + self.data.len() as i64 - 1
        }
    }
}

#[cfg(feature = "serde")]
mod de {
    use super::Page;

    #[derive(serde::Deserialize)]
    struct Numbers {
        total: i64,
        per_page: i64,
        current_page: i64,
        last_page: i64,
        #[serde(default)]
        totals: Option<std::collections::BTreeMap<String, f64>>,
        #[serde(default)]
        groups: Groups,
        #[serde(default)]
        approvals: Approvals,
    }

    type Totals = Option<std::collections::BTreeMap<String, f64>>;
    type Groups = Option<std::collections::BTreeMap<String, super::Group>>;
    type Approvals = Option<std::collections::BTreeMap<String, super::RowApproval>>;

    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Shape<M> {
        /// An API Resource collection: the numbers under `meta`, the totals
        /// beside `data` (`additional`) or in `meta`.
        Resource {
            data: Vec<M>,
            meta: Numbers,
            #[serde(default)]
            totals: Totals,
            #[serde(default)]
            groups: Groups,
            #[serde(default)]
            approvals: Approvals,
        },
        /// `paginate()`: the numbers beside `data`.
        Flat {
            data: Vec<M>,
            #[serde(flatten)]
            numbers: Numbers,
        },
    }

    impl<'de, M: serde::Deserialize<'de>> serde::Deserialize<'de> for Page<M> {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let (data, mut n, totals, groups, approvals) = match Shape::deserialize(deserializer)? {
                Shape::Resource {
                    data,
                    meta,
                    totals,
                    groups,
                    approvals,
                } => (data, meta, totals, groups, approvals),
                Shape::Flat { data, numbers } => (data, numbers, None, None, None),
            };
            Ok(Page {
                data,
                total: n.total,
                per_page: n.per_page,
                current_page: n.current_page,
                last_page: n.last_page,
                totals: totals.or(n.totals.take()),
                groups: groups.or(n.groups.take()),
                approvals: approvals.or(n.approvals.take()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_on_a_page() {
        let page = Page::new(vec![1, 2, 3], 23, 10, 3, 3);
        assert_eq!((page.from(), page.to(), page.has_more()), (21, 23, false));
        let empty: Page<i32> = Page::new(vec![], 0, 10, 1, 1);
        assert_eq!((empty.from(), empty.to()), (0, 0));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn totals_from_either_of_laravels_shapes() {
        let flat: Page<i32> = serde_json::from_str(
            r#"{"data":[1],"total":40,"per_page":25,"current_page":1,"last_page":2,"totals":{"amount":128400.5}}"#,
        )
        .unwrap();
        assert_eq!(flat.totals.unwrap()["amount"], 128400.5);
        let resource: Page<i32> = serde_json::from_str(
            r#"{"data":[1],"meta":{"total":40,"per_page":25,"current_page":1,"last_page":2},"totals":{"qty":3}}"#,
        )
        .unwrap();
        assert_eq!(resource.totals.unwrap()["qty"], 3.0);
        let none: Page<i32> = serde_json::from_str(
            r#"{"data":[],"total":0,"per_page":25,"current_page":1,"last_page":1}"#,
        )
        .unwrap();
        assert!(none.totals.is_none());
        // Without totals, `null`: what a `Table` takes as none.
        assert!(serde_json::to_string(&none)
            .unwrap()
            .contains(r#""totals":null"#));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn approvals_from_either_shape_and_null_without() {
        let flat: Page<i32> = serde_json::from_str(
            r#"{"data":[1,2],"total":2,"per_page":25,"current_page":1,"last_page":1,"approvals":{"1":{"state":"waiting","asked_of":"7","asked_of_name":"Grace"}}}"#,
        )
        .unwrap();
        let approvals = flat.approvals.unwrap();
        assert_eq!(
            approvals["1"],
            RowApproval {
                state: "waiting".into(),
                asked_of: "7".into(),
                asked_of_name: Some("Grace".into()),
                step: None,
                steps: None,
            }
        );
        assert!(!approvals.contains_key("2"));
        let resource: Page<i32> = serde_json::from_str(
            r#"{"data":[1],"meta":{"total":1,"per_page":25,"current_page":1,"last_page":1,"approvals":{"1":{"state":"approved","asked_of":"7","step":2,"steps":2}}}}"#,
        )
        .unwrap();
        let one = &resource.approvals.unwrap()["1"];
        assert_eq!(
            (one.state.as_str(), one.step, one.steps),
            ("approved", Some(2), Some(2))
        );
        let none: Page<i32> = serde_json::from_str(
            r#"{"data":[],"total":0,"per_page":25,"current_page":1,"last_page":1}"#,
        )
        .unwrap();
        assert!(none.approvals.is_none());
        assert!(serde_json::to_string(&none)
            .unwrap()
            .contains(r#""approvals":null"#));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn groups_from_either_shape_and_null_without() {
        let flat: Page<i32> = serde_json::from_str(
            r#"{"data":[1],"total":40,"per_page":25,"current_page":1,"last_page":2,"groups":{"Ada":{"count":7,"totals":{"amount":12.5}},"":{"count":1}}}"#,
        )
        .unwrap();
        let groups = flat.groups.unwrap();
        assert_eq!(groups["Ada"].count, 7);
        assert_eq!(groups["Ada"].totals.as_ref().unwrap()["amount"], 12.5);
        assert_eq!(
            groups[""],
            Group {
                count: 1,
                totals: None
            }
        );
        let resource: Page<i32> = serde_json::from_str(
            r#"{"data":[1],"meta":{"total":40,"per_page":25,"current_page":1,"last_page":2},"groups":{"open":{"count":3}}}"#,
        )
        .unwrap();
        assert_eq!(resource.groups.unwrap()["open"].count, 3);
        let none = Page::new(vec![1], 1, 25, 1, 1);
        assert!(serde_json::to_string(&none)
            .unwrap()
            .contains(r#""groups":null"#));
    }
}
