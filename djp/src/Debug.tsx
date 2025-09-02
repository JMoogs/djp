import { useEffect, useState } from "react";
import { lookupTermByMeaning } from "./ffi";

export default function Debug() {
  // Load a kanji so we can view the data structure
  const [kanjiData, setKanjiData] = useState<any>(null);

  const loadKanji = () => {
    lookupTermByMeaning("japan")
      .then((data) => {
        console.log("Kanji data loaded:", data);
        setKanjiData(data);
      })
      .catch((error) => {
        console.log("Error loading kanji data:", error);
      });
  };

  useEffect(() => {
    loadKanji();
  }, []);

  return (
    <>
      <h1 className="text-5xl font-extrabold mb-4 text-primary drop-shadow-lg">
        Debug page
      </h1>
      <pre className="bg-neutral-focus text-base-content p-4 rounded-md overflow-auto max-h-96 text-sm custom-scrollbar">
        {" "}
        {/* DaisyUI colors for code block */}
        {JSON.stringify(kanjiData, null, 2)}
      </pre>

      <button
        className="btn btn-primary mt-4"
        onClick={() => alert("Got removed")}
      >
        Rebuild Index
      </button>
    </>
  );
}
