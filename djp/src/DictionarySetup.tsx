import { useEffect, useState } from "react";
import { getDictionaryMetadata, loadYomitanDictionary } from "./ffi.ts";
import { open } from "@tauri-apps/plugin-dialog";

export default function DictionarySetup() {
  const updateMetadata = () => {
    getDictionaryMetadata().then((data) => {
      console.log("Updated Dictionary Metadata:", data);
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
          console.log("Yomitan dictionary added successfully.");
          updateMetadata();
        })
        .catch((error) => {
          console.error("Error adding Yomitan dictionary:", error);
        });
    }

  }

  const [meta, setMeta] = useState<any>(null);

  useEffect(() => {
    updateMetadata();
  }, []);

  return (
    <div className="p-6 bg-base-100 min-h-screen">
      <h2 className="text-2xl font-semibold text-base-content mb-6">Yomitan Dictionary Management</h2>

      <div className="flex gap-4 mb-8">
        <button
          className="btn btn-primary shadow-md transition duration-300 ease-in-out transform hover:scale-105"
          onClick={() => addYomitan()}
        >
          ➕ Add Yomitan Dictionary
        </button>

        <button
          className="btn btn-neutral shadow-md transition duration-300 ease-in-out transform hover:scale-105"
          onClick={() => updateMetadata()}
        >
          🔄 Refresh Metadata
        </button>
      </div>

      <div className="card bg-base-200 shadow-xl border border-base-300">
        <div className="card-body">
          <h3 className="card-title text-base-content mb-2">Dictionary Metadata:</h3>
          <pre className="bg-neutral-focus text-base-content p-4 rounded-md overflow-auto max-h-96 text-sm custom-scrollbar"> {/* DaisyUI colors for code block */}
            {JSON.stringify(meta, null, 2)}
          </pre>
        </div>
      </div>
    </div>
  );
}
