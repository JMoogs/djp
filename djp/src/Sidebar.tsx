import { loadConfig, saveConfig } from "./ffi";
import "./style.css";
import { useState, useEffect } from "react";

export default function Sidebar({ setCurrentScreen }: any) {
  const daisyUiThemes = [
    "system",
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

  const [currentTheme, setCurrentTheme] = useState<string | undefined>(
    undefined,
  );

  useEffect(() => {
    const initializeTheme = async () => {
      const config = await loadConfig();
      if (config.theme) {
        document.documentElement.setAttribute("data-theme", config.theme);
        setCurrentTheme(config.theme);
      }
    };
    initializeTheme();
  }, []);

  const handleThemeChange = async (
    event: React.ChangeEvent<HTMLSelectElement>,
  ) => {
    const newTheme = event.target.value;
    if (newTheme === "system") {
      document.documentElement.removeAttribute("data-theme");
      setCurrentTheme(undefined);
      const config = await loadConfig();
      await saveConfig({ ...config, theme: undefined });
      return;
    }
    document.documentElement.setAttribute("data-theme", newTheme);
    setCurrentTheme(newTheme);
    const config = await loadConfig();
    await saveConfig({ ...config, theme: newTheme });
  };

  return (
    <div className="sidebar border-r mr-2 flex flex-col justify-between w-48 flex-shrink-0">
      <div>
        <SidebarButton
          text="Dictionary Setup"
          onClick={() => setCurrentScreen("dictionarySetup")}
        />
        <SidebarButton
          text="Lookup"
          onClick={() => setCurrentScreen("lookup")}
        />
        <SidebarButton text="Debug" onClick={() => setCurrentScreen("debug")} />
      </div>

      <div className="p-2">
        <label
          htmlFor="theme-select"
          className="block text-sm font-medium text-base-content mb-1"
        >
          Select Theme:
        </label>
        <select
          id="theme-select"
          className="select select-bordered w-full max-w-xs"
          onChange={handleThemeChange}
          value={currentTheme}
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

function SidebarButton({
  text,
  onClick,
}: {
  text: String;
  onClick: () => void;
}) {
  return (
    <button className="sidebar-button btn btn-ghost w-full" onClick={onClick}>
      {text}
    </button>
  );
}
