use super::{KanjiInfoInner, SourceID, TagInfoIndex, TagInfoInner, VocabStore};

/// A trait for types that can be converted to and from sled's byte representation before being
/// stored and retrieved from the database.
pub(crate) trait SledType {
    fn from_sled(value: &[u8]) -> Self;
    fn to_sled(&self) -> Vec<u8>;
}

impl SledType for SourceID {
    fn from_sled(value: &[u8]) -> Self {
        SourceID(u16::from_be_bytes(value.try_into().unwrap()))
    }

    fn to_sled(&self) -> Vec<u8> {
        self.0.to_be_bytes().to_vec()
    }
}

impl SledType for TagInfoInner {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

impl SledType for KanjiInfoInner {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

impl SledType for TagInfoIndex {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

impl SledType for VocabStore {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

/// A module for merge operations on sled database entries
pub mod merges {
    use crate::dicts::{KanjiInfoInner, TermInfoInner, VocabStore};

    use super::SledType;

    pub(crate) fn kanji_merge_operator(
        _key: &[u8],
        old_value: Option<&[u8]>,
        new_value: &[u8],
    ) -> Option<Vec<u8>> {
        let new: KanjiInfoInner = KanjiInfoInner::from_sled(new_value);
        match old_value {
            None => Some(new.to_sled()),
            Some(old) => {
                let mut old = KanjiInfoInner::from_sled(old);
                old.merge(new);
                return Some(old.to_sled());
            }
        }
    }

    pub(crate) fn term_merge_operator(
        _key: &[u8],
        old_value: Option<&[u8]>,
        new_value: &[u8],
    ) -> Option<Vec<u8>> {
        let new: TermInfoInner = TermInfoInner::from_sled(new_value);
        match old_value {
            None => Some(new.to_sled()),
            Some(old) => {
                let mut old = TermInfoInner::from_sled(old);
                old.merge(new);
                return Some(old.to_sled());
            }
        }
    }

    pub(crate) fn vocab_store_merge_operator(
        _key: &[u8],
        old_value: Option<&[u8]>,
        new_value: &[u8],
    ) -> Option<Vec<u8>> {
        match old_value {
            None => Some(new_value.to_vec()),
            Some(old) => {
                let mut old_store = VocabStore::from_sled(old);
                let new_store = VocabStore::from_sled(new_value);
                old_store.merge(new_store);
                return Some(old_store.to_sled());
            }
        }
    }
}
