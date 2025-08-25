use super::Result;
use crate::anki::ankiconnect::{
    AnkiConnectClient,
    types::{NewNote, Note, NotesQuery},
};

impl AnkiConnectClient {
    /// Adds a new note to the collection.
    pub async fn add_note(&self, note: &NewNote) -> Result<i64> {
        self.post("addNote", Some(serde_json::json!({ "note": note })))
            .await
    }

    /// Adds multiple new notes to the collection.
    pub async fn add_notes(&self, notes: &[NewNote]) -> Result<Vec<i64>> {
        self.post("addNotes", Some(serde_json::json!({ "notes": notes })))
            .await
    }

    /// Finds notes using a query.
    pub async fn find_notes(&self, query: &str) -> Result<Vec<i64>> {
        self.post("findNotes", Some(serde_json::json!({ "query": query })))
            .await
    }

    /// Gets information for notes from either a list of note IDs or a search query.
    pub async fn notes_info(&self, search: NotesQuery) -> Result<Vec<Note>> {
        self.post(
            "notesInfo",
            Some(match search {
                NotesQuery::NoteIds(ids) => serde_json::json!({ "notes": ids }),
                NotesQuery::Query(query) => serde_json::json!({ "query": query }),
            }),
        )
        .await
    }

    /// Removes all empty notes from the collection.
    pub async fn remove_empty_notes(&self) -> Result<i64> {
        self.post("removeEmptyNotes", None::<()>).await
    }
}
