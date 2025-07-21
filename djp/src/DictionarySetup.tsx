import { useEffect, useState } from "react";
import { getDictionaryMetadata, loadYomitanDictionary, removeDictionary } from "./ffi.ts";
import { open } from "@tauri-apps/plugin-dialog";

interface DictionaryMetadata {
  created: string,
  path: string,
  dictionaries: DictionaryInfo[];
  last_source_id: number;
}

interface DictionaryInfo {
  id: number;
  title: string;
  revision: string;
  author: string;
  description: string | null;
  frequency_mode: string | null;
}

export default function DictionarySetup() {
  const updateMetadata = () => {
    getDictionaryMetadata().then((data) => {
      setMeta(data);
    }).catch((error) => {
      console.error("Error updating dictionary metadata:", error);
    });
  }

  const addYomitan = async () => {
    const file = await open({
      multiple: false,
      directory: false,
      filters: [{
        name: "Yomitan Dictionary (zip)",
        extensions: ["zip"]
      }]
    });
    if (file) {
      loadYomitanDictionary(file)
        .then(() => {
          updateMetadata();
        })
        .catch((error) => {
          console.error("Error adding Yomitan dictionary:", error);
        });
    }
  }

  const removeDict = (id: number) => {
    removeDictionary(id)
      .then(() => {
        updateMetadata();
      })
      .catch((error) => {
        console.error("Error removing dictionary:", error);
      });
  }

  const [meta, setMeta] = useState<DictionaryMetadata | null>(null);

  useEffect(() => {
    updateMetadata();
  }, []);

  return (
    <div className="p-6 bg-base-100 min-h-screen text-base-content">
      <h2 className="text-3xl font-bold mb-6 flex items-center gap-3">
        📖 Yomitan Dictionary Management
      </h2>

      <div className="flex gap-4 mb-8">
        <button
          className="btn btn-primary shadow-lg hover:shadow-xl transition-all duration-300 ease-in-out flex items-center gap-2"
          onClick={() => addYomitan()}
        >
          ➕ Add Yomitan Dictionary
        </button>

        <button
          className="btn btn-neutral shadow-lg hover:shadow-xl transition-all duration-300 ease-in-out flex items-center gap-2"
          onClick={() => updateMetadata()}
        >
          🔄 Refresh Metadata
        </button>
      </div>

      {meta && (
        <div className="card bg-base-200 shadow-xl border border-base-300">
          <div className="card-body">
            <h3 className="card-title text-2xl mb-4 border-b pb-2 border-base-300">Dictionary Details:</h3>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4 text-lg">
              <p><strong>Storage Path:</strong> <span className="text-primary-focus">{meta.path}</span></p>
              <p><strong>Created:</strong> {new Date(parseInt(meta.created) * 1000).toLocaleDateString()}</p>
            </div>

            <h4 className="text-xl font-semibold mt-6 mb-4 border-b pb-2 border-base-300">Loaded Dictionaries:</h4>
            {meta.dictionaries.length > 0 ? (
              <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
                {meta.dictionaries.map((dict) => (
                  <div key={dict.id} className="card bg-base-300 shadow-md border border-base-content/20">
                    <div className="card-body p-4">
                      <div className="flex justify-between items-start">
                        <h5 className="card-title text-xl mb-2">{dict.title}</h5>
                        <button className="btn btn-xs btn-circle btn-error" onClick={() => removeDict(dict.id)}>
                          ✕
                        </button>
                      </div>
                      <p className="text-sm text-base-content/80"><strong>ID:</strong> {dict.id}</p>
                      <p className="text-sm text-base-content/80"><strong>Author:</strong> {dict.author}</p>
                      <p className="text-sm text-base-content/80"><strong>Revision:</strong> {dict.revision}</p>
                      {dict.description && (
                        <p className="text-sm text-base-content/80 mt-2"><strong>Description:</strong> {dict.description}</p>
                      )}
                      {dict.frequency_mode && (
                        <p className="text-sm text-base-content/80"><strong>Frequency Mode:</strong> {dict.frequency_mode}</p>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-lg text-base-content/70">No dictionaries loaded yet. Add one to get started! 📚</p>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
