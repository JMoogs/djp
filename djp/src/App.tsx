import { useState } from "react";
import DictionarySetup from "./DictionarySetup";
import Sidebar from "./Sidebar";
import Lookup from "./Lookup";

function App() {

  // State to manage the current page
  const [currentScreen, setCurrentScreen] = useState("dictionarySetup");


  return (
    <div className="flex h-screen w-screen">
      <Sidebar setCurrentScreen={setCurrentScreen} />
      <div className="flex-grow overflow-auto">
        {currentScreen === "dictionarySetup" ? <DictionarySetup /> : null}
        {currentScreen === "lookup" ? <Lookup /> : null}
      </div>
    </div>
  )

}

export default App;

