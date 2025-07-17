import { useEffect, useState } from "react";
import { getDictionaryMetadata, loadYomitanDictionary } from "./ffi.ts";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

function App() {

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
        name: "Yomitan Dictionary",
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
    <main className="container">
      <h1>Welcome to DJP</h1>
      <button onClick={() => addYomitan()}>Add Yomitan Dictionary</button>
      <button onClick={() => updateMetadata()}>Refresh Metadata</button>
      <p>Dictionary Metadata:</p>
      <pre>{JSON.stringify(meta, null, 2)}</pre>
    </main>
  );
}

export default App;

