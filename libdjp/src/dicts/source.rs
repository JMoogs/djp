use serde::{Deserialize, Serialize};

use crate::dicts::{
    DeinflectionRule, Frequency, Ipa, Meaning, Pitch, Reading, SourceID, TagInfo, TermMeaning,
};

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

impl Sourced for Ipa {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for Meaning {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for Pitch {
    fn get_source(&self) -> &SourceInfo {
        &self.source
    }
}

impl Sourced for Reading {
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
