//! ID and last selection over domain-declared typed collections.

use std::collections::{BTreeMap, BTreeSet};

use crate::projection::{FieldProjection, valid_path};
use crate::{ContractError, ContractResult};

/// One domain-declared collection and its single formal identity path.
#[derive(Debug, Clone, Copy)]
pub struct CollectionRule<'a> {
    pub path: &'a str,
    pub identity: &'a str,
    pub ordered: bool,
}

/// Validated selection for one collection; IDs are applied before last.
#[derive(Debug, Clone, Default)]
pub struct CollectionSelection {
    ids: Option<BTreeSet<String>>,
    identity: Option<String>,
    last: bool,
}

impl CollectionSelection {
    pub fn identity(&self) -> Option<&str> {
        self.identity.as_deref()
    }

    /// Filter an owned query snapshot without copying or changing stored data.
    pub fn retain<T>(&self, items: &mut Vec<T>, identity: impl Fn(&T) -> Option<&str>) {
        if let Some(ids) = &self.ids {
            items.retain(|item| identity(item).is_some_and(|id| ids.contains(id)));
        }
        if self.last && items.len() > 1 {
            let last = items.pop().expect("non-empty selected collection");
            items.clear();
            items.push(last);
        }
    }

    pub fn select<'a, T>(
        &self,
        items: &'a [T],
        identity: impl Fn(&T) -> Option<&str>,
    ) -> Vec<&'a T> {
        let selected: Vec<_> = items
            .iter()
            .filter(|item| {
                self.ids
                    .as_ref()
                    .is_none_or(|ids| identity(item).is_some_and(|id| ids.contains(id)))
            })
            .collect();
        if self.last {
            selected.last().copied().into_iter().collect()
        } else {
            selected
        }
    }
}

/// Parse selectors only for projected, domain-declared collection paths.
pub fn parse(
    args: &[String],
    rules: &[CollectionRule<'_>],
    projection: &FieldProjection,
) -> ContractResult<BTreeMap<String, CollectionSelection>> {
    let invalid = || {
        ContractError::new(
            "invalid_select",
            "Invalid, duplicate or unused collection selection.",
        )
    };
    let mut result = BTreeMap::<String, CollectionSelection>::new();
    for input in args {
        let (path, value) = input.split_once('=').ok_or_else(invalid)?;
        if !valid_path(path) || value.is_empty() || value.contains('=') {
            return Err(invalid());
        }
        let (rule, last) = rules
            .iter()
            .find_map(|rule| {
                if path == rule.path && value == "last" {
                    Some((rule, true))
                } else if path == format!("{}.{}", rule.path, rule.identity) {
                    Some((rule, false))
                } else {
                    None
                }
            })
            .ok_or_else(invalid)?;
        if !projection.includes(rule.path) {
            return Err(invalid());
        }
        let entry = result.entry(rule.path.to_owned()).or_default();
        if last {
            if !rule.ordered || entry.last {
                return Err(invalid());
            }
            entry.last = true;
        } else {
            if entry.ids.is_some() {
                return Err(invalid());
            }
            let mut values = BTreeSet::new();
            for value in value.split(',') {
                if value.is_empty() || value.trim() != value || !values.insert(value.to_owned()) {
                    return Err(invalid());
                }
            }
            entry.ids = Some(values);
            entry.identity = Some(rule.identity.to_owned());
        }
    }
    Ok(result)
}

/// Domain-defined typed collection access; Core owns the selection mechanics.
pub trait CollectionContract {
    fn collection_rules() -> &'static [CollectionRule<'static>];
    fn apply_selections(&mut self, selections: &BTreeMap<String, CollectionSelection>);
}

#[cfg(test)]
mod tests;
