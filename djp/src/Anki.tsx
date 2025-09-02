import { useState, useEffect } from "react";
import {
  getAnkiDeckNames,
  getAnkiModelNames,
  getAnkiModelFields,
  saveAnkiFieldMapping,
  getAnkiFieldMappings,
  deleteAnkiFieldMapping,
  getAnkiTargetDeck,
  getAnkiTargetModel,
  setAnkiTargetModel,
  setAnkiTargetDeck,
} from "./ffi";

export default function Anki() {
  // Deck selection (separate from mappings)
  const [deckNames, setDeckNames] = useState<string[]>([]);
  const [selectedDeck, setSelectedDeck] = useState<string>("");

  const [selectedTargetModel, setSelectedTargetModel] = useState<string>("");

  // Model/field mapping state
  const [modelNames, setModelNames] = useState<string[]>([]);
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [modelFields, setModelFields] = useState<string[]>([]);
  const [mappings, setMappings] = useState<AnkiFieldMapping[]>([]);
  const [currentMapping, setCurrentMapping] = useState<AnkiFieldMapping>({
    model_name: "",
    expression: "",
  });

  // UI state
  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    // Fetch deck names, model names, and mappings when component mounts
    loadTargetSettings();
    loadSavedMappings();
    fetchModelNames();
    fetchDeckNames();
  }, []);

  useEffect(() => {
    // When a model is selected, fetch its fields
    if (selectedModel) {
      fetchModelFields(selectedModel);

      // Check if we have a mapping for this model
      const existingMapping = mappings.find(
        (m) => m.model_name === selectedModel,
      );
      if (existingMapping) {
        setCurrentMapping(existingMapping);
      } else {
        // Create new mapping with just the model name
        setCurrentMapping({
          model_name: selectedModel,
          expression: "",
        });
      }
    }
  }, [selectedModel, mappings]);

  // Load saved mappings from backend
  const loadSavedMappings = async () => {
    try {
      setLoading(true);
      setError(null);
      const mappings = await getAnkiFieldMappings();
      setMappings(mappings);
    } catch (err) {
      console.error("Failed to load field mappings:", err);
      setMappings([]);
    } finally {
      setLoading(false);
    }
  };

  // Load target deck and model from bankend
  const loadTargetSettings = async () => {
    console.log("Loading target deck/model...");
    try {
      setLoading(true);
      setError(null);
      const targetDeck = await getAnkiTargetDeck();
      const targetModel = await getAnkiTargetModel();
      if (targetDeck) {
        setSelectedDeck(targetDeck);
        console.log("Loaded target deck:", targetDeck);
      }
      if (targetModel) {
        setSelectedTargetModel(targetModel);
      }
    } catch (err) {
      console.error("Failed to load target deck/model:", err);
    } finally {
      setLoading(false);
    }
  };

  const fetchDeckNames = async () => {
    try {
      setLoading(true);
      setError(null);
      const names = await getAnkiDeckNames();
      setDeckNames(names);
    } catch (err) {
      setError(`Failed to fetch Anki deck names: ${err}`);
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const fetchModelNames = async () => {
    try {
      setLoading(true);
      setError(null);
      const names = await getAnkiModelNames();
      setModelNames(names);
    } catch (err) {
      setError(`Failed to fetch Anki model names: ${err}`);
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const fetchModelFields = async (modelName: string) => {
    try {
      setLoading(true);
      setError(null);
      const fields = await getAnkiModelFields(modelName);
      setModelFields(fields);
    } catch (err) {
      setError(`Failed to fetch fields for model ${modelName}: ${err}`);
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const handleModelChange = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const value = e.target.value;
    setSelectedModel(value);
  };

  const handleTargetModelChange = async (
    e: React.ChangeEvent<HTMLSelectElement>,
  ) => {
    const value = e.target.value;
    setSelectedTargetModel(value);
    await setAnkiTargetModel(value);
  };

  const handleDeckChange = async (e: React.ChangeEvent<HTMLSelectElement>) => {
    const value = e.target.value;
    setSelectedDeck(value);
    await setAnkiTargetDeck(value);
  };

  const updateCurrentMapping = (key: keyof AnkiFieldMapping, value: string) => {
    setCurrentMapping((prev) => ({
      ...prev,
      [key]: value,
    }));
  };

  const saveMapping = async () => {
    // Validate required fields
    if (!currentMapping.model_name || !currentMapping.expression) {
      setError("Please select a model and map at least the Expression field");
      return;
    }

    try {
      setLoading(true);
      setError(null);
      await saveAnkiFieldMapping(currentMapping);

      // Update our local state
      await loadSavedMappings();
      setError(null);
    } catch (err) {
      setError(`Failed to save field mapping: ${err}`);
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const deleteMapping = async () => {
    if (!selectedModel) {
      return;
    }

    try {
      setLoading(true);
      setError(null);
      await deleteAnkiFieldMapping(selectedModel);

      // Reset the current mapping
      setCurrentMapping({
        model_name: selectedModel,
        expression: "",
      });

      // Reload mappings
      await loadSavedMappings();
    } catch (err) {
      setError(`Failed to delete mapping: ${err}`);
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  // Available fields that can be mapped to Anki fields
  const availableTermFields = [
    { id: "expression", label: "Expression", required: true },
    { id: "context_sentence", label: "Context Sentence" },
    { id: "context_sentence_furigana", label: "Context Sentence Furigana" },
    {
      id: "context_sentence_translation",
      label: "Context Sentence Translation",
    },
    { id: "furigana", label: "Furigana" },
    { id: "expression_audio", label: "Expression Audio" },
    { id: "expression_image", label: "Expression Image" },
    { id: "expression_video", label: "Expression Video" },
    { id: "source_url", label: "Source URL" },
    { id: "source_title", label: "Source Title" },
    { id: "frequencies", label: "Frequencies" },
    { id: "frequency_average", label: "Frequency Average" },
    { id: "pitch", label: "Pitch" },
    { id: "meanings", label: "Meanings" },
  ];

  return (
    <div className="p-6 bg-base-100 min-h-screen text-base-content">
      <h2 className="text-3xl font-bold mb-6 flex items-center gap-3">
        🔄 Anki Integration
      </h2>

      {error && (
        <div className="alert alert-error mb-6 shadow-lg">
          <svg
            xmlns="http://www.w3.org/2000/svg"
            className="stroke-current shrink-0 h-6 w-6"
            fill="none"
            viewBox="0 0 24 24"
          >
            <path
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeWidth="2"
              d="M10 14l2-2m0 0l2-2m-2 2l-2-2m2 2l2 2m7-2a9 9 0 11-18 0 9 9 0 0118 0z"
            />
          </svg>
          <span>{error}</span>
          <button className="btn btn-sm" onClick={() => setError(null)}>
            Dismiss
          </button>
        </div>
      )}

      {loading && (
        <div className="flex justify-center mb-6">
          <span className="loading loading-spinner loading-lg text-primary"></span>
        </div>
      )}

      {/* Deck Selection Section */}
      <div className="card bg-base-200 border border-base-300 mb-6">
        <div className="card-body">
          <h4 className="card-title text-xl mb-4 border-b pb-2 border-base-300">
            Anki Deck Selection
          </h4>

          <div className="form-control w-full max-w-md">
            <label className="label">
              <span className="label-text font-medium">
                Select Target Deck <span className="text-error">*</span>
              </span>
            </label>
            <select
              className="select select-bordered w-full"
              value={selectedDeck}
              onChange={handleDeckChange}
              disabled={loading || deckNames.length === 0}
            >
              {deckNames.length === 0 && <option>No decks found</option>}
              {deckNames.map((deck) => (
                <option key={deck} value={deck}>
                  {deck}
                </option>
              ))}
            </select>
            <label className="label">
              <span className="label-text-alt text-base-content/70">
                The deck where new cards will be added
              </span>
            </label>
          </div>

          <div className="form-control w-full max-w-md">
            <label className="label">
              <span className="label-text font-medium">
                Select Target Card Type<span className="text-error">*</span>
              </span>
            </label>
            <select
              className="select select-bordered w-full"
              value={selectedTargetModel}
              onChange={handleTargetModelChange}
              disabled={loading || modelNames.length === 0}
            >
              {modelNames.length === 0 && <option>No models found</option>}
              {modelNames.map((model) => (
                <option key={model} value={model}>
                  {model}
                </option>
              ))}
            </select>
            <label className="label">
              <span className="label-text-alt text-base-content/70">
                The card model of which new cards will be created
              </span>
            </label>
          </div>

          <div className="flex gap-4 mt-2">
            <button
              className="btn btn-outline btn-sm"
              onClick={fetchDeckNames}
              disabled={loading}
            >
              🔄 Refresh Deck List
            </button>
          </div>
        </div>
      </div>

      {/* Field Mapping Section */}
      <div className="card bg-base-200 border border-base-300">
        <div className="card-body">
          <h4 className="card-title text-xl mb-4 border-b pb-2 border-base-300">
            Field Mapping
          </h4>

          <div className="form-control w-full max-w-md mb-6">
            <label className="label">
              <span className="label-text font-medium">
                Select Note Type <span className="text-error">*</span>
              </span>
            </label>
            <select
              className="select select-bordered w-full"
              value={selectedModel}
              onChange={handleModelChange}
              disabled={loading || modelNames.length === 0}
            >
              <option value="">- Select Note Type -</option>
              {modelNames.map((model) => (
                <option key={model} value={model}>
                  {model}
                </option>
              ))}
            </select>
            <label className="label">
              <span className="label-text-alt text-base-content/70">
                Choose the note type for field mapping
              </span>
            </label>
          </div>

          <div className="flex gap-4 mb-6">
            <button
              className="btn btn-outline btn-sm"
              onClick={fetchModelNames}
              disabled={loading}
            >
              🔄 Refresh Note Types
            </button>
          </div>

          {modelFields.length > 0 && (
            <div className="bg-base-300 p-4 rounded-lg border border-base-400 mb-6">
              <h4 className="font-bold text-lg mb-4 pb-2 border-b border-base-400">
                Map Fields for {selectedModel}
              </h4>
              <p className="mb-6 text-base-content/80">
                Map DJP's data fields to your Anki note fields. Fields marked
                with <span className="text-error">*</span> are required.
              </p>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-x-6 gap-y-4">
                {availableTermFields.map((termField) => (
                  <div key={termField.id} className="form-control">
                    <label className="label">
                      <span className="label-text font-medium">
                        {termField.label}
                        {termField.required && (
                          <span className="text-error ml-1">*</span>
                        )}
                      </span>
                    </label>
                    <select
                      className="select select-bordered w-full"
                      value={
                        currentMapping[
                          termField.id as keyof AnkiFieldMapping
                        ] || ""
                      }
                      onChange={(e) =>
                        updateCurrentMapping(
                          termField.id as keyof AnkiFieldMapping,
                          e.target.value,
                        )
                      }
                      required={termField.required}
                    >
                      <option value="">- Not mapped -</option>
                      {modelFields.map((field) => (
                        <option key={field} value={field}>
                          {field}
                        </option>
                      ))}
                    </select>
                    <label className="label">
                      <span className="label-text-alt text-base-content/70">
                        {getFieldDescription(termField.id)}
                      </span>
                    </label>
                  </div>
                ))}
              </div>
            </div>
          )}

          <div className="flex gap-4">
            {mappings.some((m) => m.model_name === selectedModel) && (
              <button
                className="btn btn-outline btn-error"
                onClick={deleteMapping}
                disabled={!selectedModel || loading}
              >
                🗑️ Delete Mapping
              </button>
            )}
            <button
              className="btn btn-primary shadow-lg hover:shadow-xl transition-all duration-300 ease-in-out flex items-center gap-2"
              onClick={saveMapping}
              disabled={!selectedModel || !currentMapping.expression || loading}
            >
              💾 Save Field Mapping
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

// Helper function to provide descriptions for each field type
function getFieldDescription(fieldId: string): string {
  switch (fieldId) {
    case "expression":
      return "The Japanese word/phrase (required)";
    case "context_sentence":
      return "A sentence containing the expression";
    case "context_sentence_furigana":
      return "Context sentence with furigana readings";
    case "context_sentence_translation":
      return "Translation of the context sentence";
    case "furigana":
      return "Reading of the expression in hiragana/katakana";
    case "expression_audio":
      return "Audio pronunciation of the expression";
    case "expression_image":
      return "Image related to the expression";
    case "expression_video":
      return "Video related to the expression";
    case "source_url":
      return "URL where the expression was found";
    case "source_title":
      return "Title of the source material";
    case "frequencies":
      return "Usage frequency statistics";
    case "frequency_average":
      return "Average frequency across dictionaries";
    case "pitch":
      return "Pitch accent information";
    case "meanings":
      return "Definition and meaning of the expression";
    default:
      return "";
  }
}
