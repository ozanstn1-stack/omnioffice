import { useEffect, useRef, useState } from "react";
import { useT } from "../../../lib/i18n";

export interface SymbolCategory {
  id: "legal" | "currency" | "math" | "typography";
  labelKey: string;
  symbols: readonly string[];
}

export const SYMBOL_CATEGORIES: readonly SymbolCategory[] = [
  { id: "legal", labelKey: "writer.symbolsLegal", symbols: ["§", "¶", "©", "®", "™", "№", "†", "‡"] },
  { id: "currency", labelKey: "writer.symbolsCurrency", symbols: ["₺", "€", "$", "£", "¥", "₿", "¢"] },
  {
    id: "math",
    labelKey: "writer.symbolsMath",
    symbols: ["±", "×", "÷", "≠", "≤", "≥", "≈", "∞", "√", "∑", "π", "°", "‰"],
  },
  {
    id: "typography",
    labelKey: "writer.symbolsTypography",
    symbols: ["—", "–", "…", "«", "»", "“", "”", "•", "→", "←", "✓", "✗"],
  },
];

export function SymbolPickerPopover({ onPick, onClose }: { onPick: (symbol: string) => void; onClose: () => void }) {
  const t = useT();
  const [category, setCategory] = useState<SymbolCategory["id"]>("legal");
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (panelRef.current && !panelRef.current.contains(event.target as Node)) onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose]);

  const active = SYMBOL_CATEGORIES.find((c) => c.id === category) ?? SYMBOL_CATEGORIES[0]!;

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-label={t("writer.insertSymbol")}
      className="fixed bottom-12 right-6 z-50 w-72 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-3 shadow-xl"
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-xs font-semibold">{t("writer.insertSymbol")}</span>
        <button type="button" className="text-xs muted hover:underline" onClick={onClose}>
          {t("common.close")}
        </button>
      </div>
      <div className="mb-2 flex flex-wrap gap-1">
        {SYMBOL_CATEGORIES.map((cat) => (
          <button
            key={cat.id}
            type="button"
            className={`rounded-md px-2 py-1 text-[11px] font-medium ${
              cat.id === category
                ? "bg-[var(--accent)] text-white"
                : "border border-[var(--border)] hover:bg-[var(--surface-2)]"
            }`}
            onClick={() => setCategory(cat.id)}
          >
            {t(cat.labelKey)}
          </button>
        ))}
      </div>
      <div className="grid grid-cols-6 gap-1">
        {active.symbols.map((sym) => (
          <button
            key={sym}
            type="button"
            aria-label={sym}
            className="flex h-9 items-center justify-center rounded-md border border-[var(--border)] text-base hover:bg-[var(--surface-2)]"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              onPick(sym);
              onClose();
            }}
          >
            {sym}
          </button>
        ))}
      </div>
    </div>
  );
}
