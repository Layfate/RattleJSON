//! JSON objects, which keep their members in order.

use crate::Value;

/// A JSON object: members in the order they were written or inserted.
///
/// Lookups scan the members, which is quick for the small objects most JSON
/// holds. An object parsed with [`DuplicateKeys::Keep`](crate::DuplicateKeys::Keep)
/// may hold a key twice; lookups then find the first.
#[derive(Debug, Clone, Default)]
pub struct Object {
    members: Vec<(String, Value)>,
}

impl Object {
    /// An empty object.
    pub fn new() -> Object {
        Object { members: Vec::new() }
    }

    /// An empty object with room for `capacity` members.
    pub fn with_capacity(capacity: usize) -> Object {
        Object { members: Vec::with_capacity(capacity) }
    }

    /// How many members it has.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether it has no members.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// The index of the first member named `key`.
    pub fn position(&self, key: &str) -> Option<usize> {
        let mut i = 0;
        while i < self.members.len() {
            if self.members[i].0.as_str() == key {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    /// The value of the member named `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self.position(key) {
            Some(i) => Some(&self.members[i].1),
            None => None,
        }
    }

    /// The value of the member named `key`, to change.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        match self.position(key) {
            Some(i) => Some(&mut self.members[i].1),
            None => None,
        }
    }

    /// Whether it has a member named `key`.
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// Sets `key` to `value`, in the place of an existing member of that name
    /// or else at the end. Returns the value it replaced.
    pub fn insert<K: Into<String>, V: Into<Value>>(&mut self, key: K, value: V) -> Option<Value> {
        let key = key.into();
        let value = value.into();
        match self.position(key.as_str()) {
            Some(i) => Some(std::mem::replace(&mut self.members[i].1, value)),
            None => {
                self.members.push((key, value));
                None
            }
        }
    }

    /// Adds a member at the end, even if one of that name exists.
    pub fn push<K: Into<String>, V: Into<Value>>(&mut self, key: K, value: V) {
        self.members.push((key.into(), value.into()));
    }

    /// Removes the first member named `key`, keeping the others in order.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        match self.position(key) {
            Some(i) => Some(self.members.remove(i).1),
            None => None,
        }
    }

    /// The members, in order.
    pub fn iter(&self) -> std::slice::Iter<'_, (String, Value)> {
        self.members.iter()
    }

    /// The members, in order, to change their values.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, (String, Value)> {
        self.members.iter_mut()
    }

    /// The keys, in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.members.iter().map(|m| m.0.as_str())
    }

    /// The values, in order.
    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.members.iter().map(|m| &m.1)
    }

    /// The members as a slice.
    pub fn as_slice(&self) -> &[(String, Value)] {
        self.members.as_slice()
    }

    /// The members, taken out.
    pub fn into_vec(self) -> Vec<(String, Value)> {
        self.members
    }

    /// Whether some key appears twice.
    pub fn has_duplicate_keys(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        for m in &self.members {
            if !seen.insert(m.0.as_str()) {
                return true;
            }
        }
        false
    }

    pub(crate) fn members_mut(&mut self) -> &mut Vec<(String, Value)> {
        &mut self.members
    }
}

impl PartialEq for Object {
    /// Objects are equal when they have the same keys with equal values, in
    /// any order, as RFC 6902's `test` requires.
    fn eq(&self, other: &Object) -> bool {
        if self.members.len() != other.members.len() {
            return false;
        }
        for m in &self.members {
            match other.get(m.0.as_str()) {
                Some(v) => {
                    if *v != m.1 {
                        return false;
                    }
                }
                None => return false,
            }
        }
        for m in &other.members {
            if !self.contains_key(m.0.as_str()) {
                return false;
            }
        }
        true
    }
}

impl From<Vec<(String, Value)>> for Object {
    fn from(members: Vec<(String, Value)>) -> Object {
        Object { members }
    }
}

impl<K: Into<String>, V: Into<Value>> FromIterator<(K, V)> for Object {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> Object {
        let mut object = Object::new();
        for (k, v) in items {
            object.insert(k, v);
        }
        object
    }
}

impl IntoIterator for Object {
    type Item = (String, Value);
    type IntoIter = std::vec::IntoIter<(String, Value)>;
    fn into_iter(self) -> Self::IntoIter {
        self.members.into_iter()
    }
}

impl<'a> IntoIterator for &'a Object {
    type Item = &'a (String, Value);
    type IntoIter = std::slice::Iter<'a, (String, Value)>;
    fn into_iter(self) -> Self::IntoIter {
        self.members.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_order_and_replaces_in_place() {
        let mut o = Object::new();
        o.insert("b", 1);
        o.insert("a", 2);
        assert_eq!(o.insert("b", 3), Some(Value::from(1)));
        let keys: Vec<&str> = o.keys().collect();
        assert_eq!(keys, ["b", "a"]);
        assert_eq!(o.get("b"), Some(&Value::from(3)));
        assert_eq!(o.remove("b"), Some(Value::from(3)));
        assert_eq!(o.len(), 1);
    }

    #[test]
    fn equality_ignores_order() {
        let x: Object = [("a", 1), ("b", 2)].into_iter().collect();
        let y: Object = [("b", 2), ("a", 1)].into_iter().collect();
        let z: Object = [("a", 1)].into_iter().collect();
        assert_eq!(x, y);
        assert_ne!(x, z);
    }

    #[test]
    fn duplicates() {
        let mut o = Object::new();
        o.push("a", 1);
        o.push("a", 2);
        assert!(o.has_duplicate_keys());
        assert_eq!(o.get("a"), Some(&Value::from(1)));
    }
}
