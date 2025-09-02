import { useState } from "react";
import DictionarySetup from "./DictionarySetup";
import Sidebar from "./Sidebar";
import Lookup from "./Lookup";
import Debug from "./Debug";
import Anki from "./Anki";

function App() {
  // State to manage the current page
  const [currentScreen, setCurrentScreen] = useState("dictionarySetup");

  return (
    <div className="flex h-screen w-screen">
      <Sidebar setCurrentScreen={setCurrentScreen} />
      <div className="flex-grow overflow-auto">
        {currentScreen === "dictionarySetup" ? <DictionarySetup /> : null}
        {currentScreen === "lookup" ? <Lookup /> : null}
        {currentScreen === "anki" ? <Anki /> : null}
        {currentScreen === "debug" ? <Debug /> : null}
      </div>
    </div>
  );
}

export default App;
