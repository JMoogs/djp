use std::collections::HashMap;

use crate::anki::ankiconnect::AnkiConnectError;
use crate::anki::ankiconnect::types::Font;
use crate::anki::ankiconnect::types::Model;
use crate::anki::ankiconnect::types::ModelCreator;
use crate::anki::ankiconnect::types::ModelFindAndReplaceRequest;
use crate::anki::ankiconnect::types::ModelTemplateShort;

use super::AnkiConnectClient;
use super::Result;

impl AnkiConnectClient {
    /// Gets the list of model names.
    pub async fn model_names(&self) -> Result<Vec<String>> {
        self.post("modelNames", None::<()>).await
    }

    /// Gets the list of model names and their corresponding IDs.
    pub async fn model_names_and_ids(&self) -> Result<HashMap<String, i64>> {
        self.post("modelNamesAndIds", None::<()>).await
    }

    /// Gets a list of models for the provided model IDs from the current user
    pub async fn find_models_by_ids(&self, model_ids: &[i64]) -> Result<Vec<Model>> {
        self.post(
            "findModelsById",
            Some(serde_json::json!({ "modelIds": model_ids })),
        )
        .await
    }

    /// Gets a list of models for the provided model names from the current user
    pub async fn find_models_by_names(&self, model_names: &[String]) -> Result<Vec<Model>> {
        self.post(
            "findModelsByName",
            Some(serde_json::json!({ "modelNames": model_names })),
        )
        .await
    }

    /// Gets the complete list of field names for the provided model name
    pub async fn model_field_names(&self, model_name: &str) -> Result<Vec<String>> {
        self.post(
            "modelFieldNames",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
    }

    /// Gets the complete list of field descriptions (the text seen in the gui editor when a field
    /// is empty) for the provided model name
    pub async fn model_field_descriptions(&self, model_name: &str) -> Result<Vec<String>> {
        self.post(
            "modelFieldDescriptions",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
    }

    /// Gets the complete list of fonts along with their font sizes
    pub async fn model_field_fonts(&self, model_name: &str) -> Result<HashMap<String, Font>> {
        self.post(
            "modelFieldFonts",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
    }

    /// Returns an object indication the fields on the question and answer side of each card
    /// template for the given model name. The question side is given first in each array.
    pub async fn model_fields_on_templates(
        &self,
        model_name: &str,
    ) -> Result<HashMap<String, Vec<Vec<String>>>> {
        self.post(
            "modelFieldsOnTemplates",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
    }

    pub async fn create_model(&self, model: ModelCreator) -> Result<Model> {
        self.post("createModel", Some(serde_json::json!(model)))
            .await
    }

    /// Returns and object indication the template content for each card connected to the provided
    /// model name
    pub async fn model_templates(
        &self,
        model_name: &str,
    ) -> Result<HashMap<String, ModelTemplateShort>> {
        self.post(
            "modelTemplates",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
    }

    /// Get the CSS styling for the provided model name
    pub async fn model_styling(&self, model_name: &str) -> Result<String> {
        let a: Result<HashMap<String, String>> = self
            .post(
                "modelStyling",
                Some(serde_json::json!({ "modelName": model_name })),
            )
            .await;

        Ok(a?
            .get("css")
            .cloned()
            .expect("CSS should be present in the response. Has the API changed?"))
    }

    /// Modify the templates of an existing model by name. Only specified cards and specified sides
    /// will be modified, all others will be left unchanged.
    pub async fn update_model_templates(
        &self,
        model_name: &str,
        templates: HashMap<String, ModelTemplateShort>,
    ) -> Result<()> {
        self.post(
            "updateModelTemplates",
            Some(serde_json::json!({
                "model": {
                    "name": model_name,
                    "templates": templates
                }
            })),
        )
        .await
    }

    /// Modify the CSS styling of an existing model by name.
    pub async fn update_model_styling(&self, model_name: &str, css: &str) -> Result<()> {
        self.post(
            "updateModelStyling",
            Some(serde_json::json!({
                "model": {
                    "name": model_name,
                    "css": css
                }
            })),
        )
        .await
    }

    /// Find and replace a string in a model
    pub async fn find_and_replace_in_model(&self, data: ModelFindAndReplaceRequest) -> Result<()> {
        self.post(
            "findAndReplaceInModel",
            Some(serde_json::json!({
                "model": data
            })),
        )
        .await
    }

    /// Rename a template in an existing model
    pub async fn model_template_rename(
        &self,
        model_name: &str,
        old_template_name: &str,
        new_template_name: &str,
    ) -> Result<()> {
        self.post(
            "modelTemplateRename",
            Some(serde_json::json!({
                "modelName": model_name,
                "oldTemplateName": old_template_name,
                "newTemplateName": new_template_name
            })),
        )
        .await
    }

    /// Reposition a template in an existing model
    ///
    /// An index of 0 will move the template to the first position.
    pub async fn model_template_reposition(
        &self,
        model_name: &str,
        template_name: &str,
        index: i64,
    ) -> Result<()> {
        self.post(
            "modelTemplateReposition",
            Some(serde_json::json!({
                "modelName": model_name,
                "templateName": template_name,
                "index": index
            })),
        )
        .await
    }

    /// Add a template to an existing model by name
    pub async fn model_template_add(
        &self,
        model_name: &str,
        template_name: &str,
        template: ModelTemplateShort,
    ) -> Result<()> {
        self.post(
            "modelTemplateAdd",
            Some(serde_json::json!({
                "modelName": model_name,
                "template": {
                    "Name": template_name,
                    "Front": template.front,
                    "Back": template.back
                }
            })),
        )
        .await
    }

    /// Remove a template from an existing model by name
    pub async fn model_template_remove(&self, model_name: &str, template_name: &str) -> Result<()> {
        self.post(
            "modelTemplateRemove",
            Some(serde_json::json!({
                "modelName": model_name,
                "templateName": template_name
            })),
        )
        .await
    }

    /// Rename the field name of a given model
    pub async fn model_field_rename(
        &self,
        model_name: &str,
        old_field_name: &str,
        new_field_name: &str,
    ) -> Result<()> {
        self.post(
            "modelFieldRename",
            Some(serde_json::json!({
                "modelName": model_name,
                "oldFieldName": old_field_name,
                "newFieldName": new_field_name
            })),
        )
        .await
    }

    /// Reposition the field within the field list of a given model
    ///
    /// An index of 0 will move the field to the first position.
    pub async fn model_field_reposition(
        &self,
        model_name: &str,
        field_name: &str,
        index: i64,
    ) -> Result<()> {
        self.post(
            "modelFieldReposition",
            Some(serde_json::json!({
                "modelName": model_name,
                "fieldName": field_name,
                "index": index
            })),
        )
        .await
    }

    /// Create a new field within a given model
    ///
    /// If an index is provided, the field will be added at that position in the list of fields. By
    /// default, the field will be added at the end of the list.
    pub async fn model_field_add(
        &self,
        model_name: &str,
        field_name: &str,
        index: Option<i64>,
    ) -> Result<()> {
        if index.is_none() {
            self.post(
                "modelFieldAdd",
                Some(serde_json::json!({
                    "modelName": model_name,
                    "fieldName": field_name,
                })),
            )
            .await
        } else {
            let index = index.unwrap();
            if index < 0 {
                return Err(AnkiConnectError::Unknown(
                    "Index must be a non-negative integer".to_string(),
                ));
            }
            self.post(
                "modelFieldAdd",
                Some(serde_json::json!({
                    "modelName": model_name,
                    "fieldName": field_name,
                    "index": index
                })),
            )
            .await
        }
    }

    /// Remove a field from a given model
    pub async fn model_field_remove(&self, model_name: &str, field_name: &str) -> Result<()> {
        self.post(
            "modelFieldRemove",
            Some(serde_json::json!({
                "modelName": model_name,
                "fieldName": field_name
            })),
        )
        .await
    }

    /// Sets the font for a field in a given model
    pub async fn model_field_set_font(
        &self,
        model_name: &str,
        field_name: &str,
        font: String,
    ) -> Result<()> {
        self.post(
            "modelFieldSetFont",
            Some(serde_json::json!({
                "modelName": model_name,
                "fieldName": field_name,
                "font": font
            })),
        )
        .await
    }

    /// Sets the font size for a field in a given model
    pub async fn model_field_set_font_size(
        &self,
        model_name: &str,
        field_name: &str,
        size: i64,
    ) -> Result<()> {
        if size <= 0 {
            return Err(AnkiConnectError::Unknown(
                "Font size must be a positive integer".to_string(),
            ));
        }
        self.post(
            "modelFieldSetFontSize",
            Some(serde_json::json!({
                "modelName": model_name,
                "fieldName": field_name,
                "fontSize": size
            })),
        )
        .await
    }

    /// Sets the description for a field in a given model
    ///
    /// Older versions of Anki (before 2.1.49) do not support this action, in which case this will
    /// return `false`.
    pub async fn model_field_set_description(
        &self,
        model_name: &str,
        field_name: &str,
        description: String,
    ) -> Result<bool> {
        self.post(
            "modelFieldSetDescription",
            Some(serde_json::json!({
                "modelName": model_name,
                "fieldName": field_name,
                "description": description
            })),
        )
        .await
    }
}
