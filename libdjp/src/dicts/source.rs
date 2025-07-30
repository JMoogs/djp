use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use crate::dicts::{DeinflectionRule, Frequency, Meaning, SourceID, TagInfo, TermMeaning};

use super::{Dictionary, DictionarySourceInfo};

/// A wrapper around a piece of information that includes the source
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Encode, Decode)]
pub(crate) struct SourcedInfo<T> {
    pub(crate) info: T,
    pub(crate) source_id: SourceID,
}

impl<T> SourcedInfo<T> {
    pub fn get_source_id(&self) -> SourceID {
        self.source_id
    }

    pub fn get_source_info<'a>(&self, dict: &Dictionary) -> Option<DictionarySourceInfo> {
        dict.lookup_source_info_inner(self.source_id)
    }
}

/// Implement Debug for SourcedInfo that only prints the info
impl<T: std::fmt::Debug> std::fmt::Debug for SourcedInfo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.info, f)
    }
}

impl<T> std::ops::Deref for SourcedInfo<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.info
    }
}

impl<T> std::ops::DerefMut for SourcedInfo<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.info
    }
}

/// A trait for types that have a source attached to the information they hold.
pub trait Sourced {
    fn get_source(&self) -> &SourceInfo;
}

/// Source information about a piece of data
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SourceInfo {
    /// The title of the source
    pub title: String,
    /// The description of the source
    pub description: Option<String>,
    /// The ID of the source
    pub(crate) source_id: SourceID,
}

impl Sourced for DeinflectionRule {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for Frequency {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for Meaning {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for TermMeaning {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for TagInfo {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}
