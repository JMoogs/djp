import "./style.css";

export default function Sidebar({ setCurrentScreen }: any) {
  return (
    <div className="sidebar border-r mr-2 flex-none w-[15%]">
      <SidebarButton text="Dictionary Setup" onClick={() => setCurrentScreen("dictionarySetup")} />
      <SidebarButton text="Lookup" onClick={() => setCurrentScreen("lookup")} />
      <SidebarButton text="Debug" onClick={() => setCurrentScreen("debug")} />
      <br />
      <input type="checkbox" value="light" className="toggle theme-controller mt-2" />
    </div >
  );
}

function SidebarButton({ text, onClick }: { text: String, onClick: () => void }) {
  return (
    <button className="sidebar-button btn btn-ghost w-full" onClick={onClick}>
      {text}
    </button>
  );
}
