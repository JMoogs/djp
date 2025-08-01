import { useEffect, useMemo, useState } from "react";
import {
  getDictionaryMetadata,
  loadYomitanDictionary,
  removeDictionary,
  setSourceOrder,
} from "./ffi.ts";
import { open } from "@tauri-apps/plugin-dialog";

interface DictionaryMetadata {
  created: string;
  path: string;
  dictionaries: DictionaryInfo[];
  last_source_id: number;
  source_order: number[];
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
  const [meta, setMeta] = useState<DictionaryMetadata | null>(null);

  const updateMetadata = () => {
    getDictionaryMetadata()
      .then(setMeta)
      .catch((error) => {
        console.error("Error updating dictionary metadata:", error);
      });
  };

  useEffect(() => {
    updateMetadata();
  }, []);

  const addYomitan = async () => {
    const file = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Yomitan Dictionary (zip)", extensions: ["zip"] }],
    });
    if (file) {
      loadYomitanDictionary(file)
        .then(updateMetadata)
        .catch((error) =>
          console.error("Error adding Yomitan dictionary:", error),
        );
    }
  };

  const removeDict = (id: number) => {
    removeDictionary(id)
      .then(updateMetadata)
      .catch((error) => console.error("Error removing dictionary:", error));
  };

  const handleReorder = async (
    currentIndex: number,
    direction: "up" | "down",
  ) => {
    if (!meta?.source_order) return;

    const newIndex = direction === "up" ? currentIndex - 1 : currentIndex + 1;
    if (newIndex < 0 || newIndex >= meta.source_order.length) return;

    // Directly reorder the source_order array to get the new list of IDs
    const newOrderIds = [...meta.source_order];
    [newOrderIds[currentIndex], newOrderIds[newIndex]] = [
      newOrderIds[newIndex],
      newOrderIds[currentIndex],
    ];

    try {
      await setSourceOrder(newOrderIds);
      updateMetadata();
    } catch (error) {
      console.error("Error setting dictionary order:", error);
    }
  };

  // Create a lookup map for efficient access to dictionary details by ID.
  const dictionaryMap = useMemo(() => {
    if (!meta?.dictionaries) {
      return new Map<number, DictionaryInfo>();
    }
    return new Map(meta.dictionaries.map((dict) => [dict.id, dict]));
  }, [meta?.dictionaries]);

  return (
    <div className="p-6 bg-base-100 min-h-screen text-base-content">
      <h2 className="text-3xl font-bold mb-6 flex items-center gap-3">
        📖 Yomitan Dictionary Management
      </h2>

      <div className="flex gap-4 mb-8">
        <button
          className="btn btn-primary shadow-lg hover:shadow-xl transition-all duration-300 ease-in-out flex items-center gap-2"
          onClick={addYomitan}
        >
          ➕ Add Dictionary
        </button>
        <button
          className="btn btn-neutral shadow-lg hover:shadow-xl transition-all duration-300 ease-in-out flex items-center gap-2"
          onClick={updateMetadata}
        >
          🔄 Refresh
        </button>
      </div>

      {meta && (
        <div className="card bg-base-200 border border-base-300">
          <div className="card-body">
            <h4 className="card-title text-xl mb-4 border-b pb-2 border-base-300">
              Loaded Dictionaries ({meta.dictionaries.length})
            </h4>
            {meta.source_order && meta.source_order.length > 0 ? (
              <div className="space-y-3">
                {meta.source_order.map((id, index) => {
                  const dict = dictionaryMap.get(id);
                  if (!dict) return null; // Don't render if dict info not found for an ID

                  return (
                    <div
                      key={dict.id}
                      className="card bg-base-100 p-4 flex flex-row items-start justify-between gap-4 border border-base-300"
                    >
                      <div className="flex-grow">
                        <h5 className="font-bold text-lg">{dict.title}</h5>
                        <div className="text-sm text-base-content/80 mt-2 space-y-1">
                          <p>
                            <strong>Author:</strong> {dict.author} |{" "}
                            <strong>Revision:</strong> {dict.revision}
                          </p>
                          {dict.frequency_mode && (
                            <p>
                              <strong>Frequency Mode:</strong>{" "}
                              <span className="badge badge-sm badge-outline">
                                {dict.frequency_mode}
                              </span>
                            </p>
                          )}
                          {dict.description && (
                            <blockquote className="pt-1 pl-2 border-l-2 border-base-content/20 text-base-content/70 italic">
                              {dict.description}
                            </blockquote>
                          )}
                        </div>
                      </div>
                      <div className="flex items-center gap-3 flex-shrink-0">
                        <div className="btn-group btn-group-vertical">
                          <button
                            className="btn btn-ghost btn-xs"
                            onClick={() => handleReorder(index, "up")}
                            disabled={index === 0}
                            aria-label="Move up"
                          >
                            ▲
                          </button>
                          <button
                            className="btn btn-ghost btn-xs"
                            onClick={() => handleReorder(index, "down")}
                            disabled={index === meta.source_order.length - 1}
                            aria-label="Move down"
                          >
                            ▼
                          </button>
                        </div>
                        <button
                          className="btn btn-circle btn-error btn-sm"
                          onClick={() => removeDict(dict.id)}
                          aria-label="Remove"
                        >
                          ✕
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <p className="text-lg text-base-content/70">
                No dictionaries loaded yet. Add one to get started! 📚
              </p>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
