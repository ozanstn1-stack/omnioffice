import { useEffect, useState } from "react";

export type ExtLang = "en" | "tr";

const LANG_KEY = "omnioffice-ext-lang";

const DICT: Record<ExtLang, Record<string, string>> = {
  en: {
    offline: "offline",
    tools: "Tools",
    home: "Home",
    reader: "Read",
    crop: "Crop & Resize",
    formfill: "Form Fill",
    compare: "Compare PDFs",
    toggleLang: "TR / EN",
    toggleTheme: "Toggle theme",
    extensions: "Extensions",
  },
  tr: {
    offline: "çevrimdışı",
    tools: "Araçlar",
    home: "Ana Sayfa",
    reader: "Oku",
    crop: "Kırp & Boyutlandır",
    formfill: "Form Doldur",
    compare: "PDF Karşılaştır",
    toggleLang: "TR / EN",
    toggleTheme: "Temayı değiştir",
    extensions: "Eklentiler",
  },
};

export function getSavedExtLang(): ExtLang {
  try {
    const val = localStorage.getItem(LANG_KEY);
    if (val === "tr" || val === "en") return val;
  } catch {
    // ignore storage errors
  }
  return typeof navigator !== "undefined" && navigator.language.toLowerCase().startsWith("tr") ? "tr" : "en";
}

export function setSavedExtLang(lang: ExtLang): void {
  try {
    localStorage.setItem(LANG_KEY, lang);
  } catch {
    // ignore storage errors
  }
}

export function trExt(lang: ExtLang, key: string): string {
  return DICT[lang][key] ?? DICT.en[key] ?? key;
}

export function useExtLang(): [ExtLang, () => void] {
  const [lang, setLang] = useState<ExtLang>(getSavedExtLang);
  useEffect(() => {
    setSavedExtLang(lang);
  }, [lang]);
  const toggle = () => setLang((prev) => (prev === "tr" ? "en" : "tr"));
  return [lang, toggle];
}
