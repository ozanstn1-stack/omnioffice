import { useEffect, useMemo, useState } from "react";
import { KeyRound, RotateCcw } from "lucide-react";
import { Badge, Button, Card, Kbd } from "./ui";
import {
  commandKeybinding,
  formatKeyEventChord,
  listCommands,
  setKeybindingOverrides,
} from "../lib/commands";
import { useT } from "../lib/i18n";
import { useSettings } from "../lib/store";

export function ShortcutsEditorCard() {
  const t = useT();
  const overrides = useSettings((s) => s.settings.shortcutOverrides);
  const update = useSettings((s) => s.update);
  const [query, setQuery] = useState("");
  const [recordingId, setRecordingId] = useState<string | null>(null);
  const currentOverrides = useMemo(() => overrides ?? {}, [overrides]);

  const commands = useMemo(() => {
    const all = listCommands().sort((a, b) => a.id.localeCompare(b.id));
    const q = query.trim().toLowerCase();
    if (!q) return all;
    return all.filter((cmd) => cmd.id.toLowerCase().includes(q) || t(cmd.titleKey).toLowerCase().includes(q));
  }, [query, t]);

  const chordOwners = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const cmd of listCommands()) {
      const binding = (commandKeybinding(cmd.id) ?? "").trim().toLowerCase();
      if (!binding) continue;
      const list = map.get(binding) ?? [];
      list.push(cmd.id);
      map.set(binding, list);
    }
    return map;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- recompute when overrides change
  }, [currentOverrides]);

  useEffect(() => {
    if (!recordingId) return;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        setRecordingId(null);
        return;
      }
      const chord = formatKeyEventChord(event);
      if (!chord) return;
      const next = { ...currentOverrides, [recordingId]: chord };
      setKeybindingOverrides(next);
      void update({ shortcutOverrides: next });
      setRecordingId(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [currentOverrides, recordingId, update]);

  const resetOne = (id: string) => {
    const next = { ...currentOverrides };
    delete next[id];
    setKeybindingOverrides(next);
    void update({ shortcutOverrides: next });
  };

  const resetAll = () => {
    setKeybindingOverrides({});
    void update({ shortcutOverrides: {} });
  };

  return (
    <Card className="p-5 flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <h3 className="font-semibold flex items-center gap-2">
          <KeyRound size={16} style={{ color: "var(--accent)" }} /> {t("settings.shortcuts.customTitle")}
        </h3>
        {Object.keys(currentOverrides).length > 0 ? (
          <Button size="sm" variant="ghost" onClick={resetAll}>
            <RotateCcw size={13} /> {t("settings.shortcuts.resetAll")}
          </Button>
        ) : null}
      </div>
      <input
        className="input input-sm"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t("settings.shortcuts.search")}
      />
      <div className="flex flex-col gap-1.5" style={{ maxHeight: 260, overflowY: "auto" }}>
        {commands.slice(0, 60).map((cmd) => {
          const effective = commandKeybinding(cmd.id);
          const conflict =
            Boolean(effective) && (chordOwners.get(effective!.trim().toLowerCase())?.length ?? 0) > 1;
          const isOverridden = Object.prototype.hasOwnProperty.call(currentOverrides, cmd.id);
          return (
            <div
              key={cmd.id}
              className="flex items-center justify-between gap-2 py-1 text-xs"
              style={{ borderBottom: "1px solid var(--border)" }}
            >
              <div className="flex flex-col min-w-0">
                <span className="truncate font-medium">{t(cmd.titleKey)}</span>
                <span className="muted truncate">{cmd.id}</span>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {conflict ? <Badge tone="warn">{t("settings.shortcuts.conflict")}</Badge> : null}
                {effective ? <Kbd>{effective}</Kbd> : <span className="muted">—</span>}
                <Button
                  size="sm"
                  variant={recordingId === cmd.id ? "primary" : "ghost"}
                  onClick={() => setRecordingId(recordingId === cmd.id ? null : cmd.id)}
                >
                  {recordingId === cmd.id ? t("settings.shortcuts.pressKeys") : t("settings.shortcuts.record")}
                </Button>
                {isOverridden ? (
                  <button
                    type="button"
                    className="icon-btn"
                    title={t("settings.shortcuts.reset")}
                    aria-label={t("settings.shortcuts.reset")}
                    onClick={() => resetOne(cmd.id)}
                  >
                    <RotateCcw size={12} />
                  </button>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>
    </Card>
  );
}
