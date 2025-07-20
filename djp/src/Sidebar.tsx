import "./style.css";

export default function Sidebar({ setCurrentScreen }: any) {
  const daisyUiThemes = [
    "light",
    "dark",
    "cupcake",
    "bumblebee",
    "emerald",
    "corporate",
    "synthwave",
    "retro",
    "cyberpunk",
    "valentine",
    "halloween",
    "garden",
    "forest",
    "aqua",
    "lofi",
    "pastel",
    "fantasy",
    "wireframe",
    "black",
    "luxury",
    "dracula",
    "cmyk",
    "autumn",
    "business",
    "acid",
    "lemonade",
    "night",
    "coffee",
    "winter",
    "dim",
    "nord",
    "sunset",
  ];

  const handleThemeChange = (event: React.ChangeEvent<HTMLSelectElement>) => {
    document.documentElement.setAttribute("data-theme", event.target.value);
  };

  return (
    <div className="sidebar border-r mr-2 flex flex-col justify-between w-48 flex-shrink-0">
      <div>
        <SidebarButton text="Dictionary Setup" onClick={() => setCurrentScreen("dictionarySetup")} />
        <SidebarButton text="Lookup" onClick={() => setCurrentScreen("lookup")} />
        <SidebarButton text="Debug" onClick={() => setCurrentScreen("debug")} />
      </div>

      <div className="p-2">
        <label htmlFor="theme-select" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1">
          Select Theme:
        </label>
        <select
          id="theme-select"
          className="select select-bordered w-full max-w-xs"
          onChange={handleThemeChange}
          defaultValue="light"
        >
          {daisyUiThemes.map((theme) => (
            <option key={theme} value={theme}>
              {theme.charAt(0).toUpperCase() + theme.slice(1)}
            </option>
          ))}
        </select>
      </div>
    </div>
  );
}

function SidebarButton({ text, onClick }: { text: String, onClick: () => void }) {
  return (
    <button className="sidebar-button btn btn-ghost w-full" onClick={onClick}>
      {text}
    </button>
  );
}
