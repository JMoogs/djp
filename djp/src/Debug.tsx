import { useEffect, useState } from "react";
import { lookupAll, rebuildDictionaryIndex } from "./ffi";

export default function Debug() {

  // Load a kanji so we can view the data structure
  const [kanjiData, setKanjiData] = useState<any>(null);

  const loadKanji = () => {
    lookupAll("語").then((data) => {
      console.log("Kanji data loaded:", data);
      setKanjiData(data);
    }).catch((error) => {
      console.log("Error loading kanji data:", error);
    })
  }

  useEffect(() => {
    loadKanji();
  }, []);

  const rebuildIndex = () => {
    // This function can be used to trigger a rebuild of the dictionary index
    // It can be called from a button or other UI element
    console.log("Rebuilding index...");
    // Call the appropriate function to rebuild the index
    rebuildDictionaryIndex().then(() => {
      console.log("Index rebuilt successfully");
    }).catch((error) => {
      console.error("Error rebuilding index:", error);
    });
  }


  return (
    <>
      <h1 className="text-5xl font-extrabold mb-4 text-primary drop-shadow-lg" >Debug page</h1>
      <pre className="bg-neutral-focus text-base-content p-4 rounded-md overflow-auto max-h-96 text-sm custom-scrollbar"> {/* DaisyUI colors for code block */}
        {JSON.stringify(kanjiData, null, 2)}
      </pre>

      <button className="btn btn-primary mt-4" onClick={() => rebuildIndex()}>Rebuild Index</button>
    </>
  )
}
