export type SutraTheme = "light" | "dark";

const THEME_STORAGE_KEY = "sutra.settings.theme";

export function loadSavedTheme(): SutraTheme {
  try {
    const raw = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (raw === "light" || raw === "dark") {
      return raw;
    }
  } catch {
    // Ignore storage access errors in restricted contexts
  }
  return "dark";
}

export function saveThemePreference(theme: SutraTheme): void {
  try {
    window.localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // Ignore storage persistence errors
  }
}

export function applyDocumentTheme(theme: SutraTheme): void {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", theme);
  }
}
