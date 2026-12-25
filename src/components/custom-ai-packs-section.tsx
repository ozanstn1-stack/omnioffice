import { useRef } from "react";
import { Download, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { Button, Card } from "./ui";
import { useT } from "../lib/i18n";
import { reportError, useToasts } from "../lib/store";
import {
  deleteCustomAiPack,
  exportCustomAiPacksJson,
  importCustomAiPacksJson,
  type CustomAiPack,
} from "../lib/custom-ai-packs";

export function CustomAiPacksSection({
  customPacks,
  activeId,
  onSelect,
  onEdit,
  onChangePacks,
}: {
  customPacks: CustomAiPack[];
  activeId: string;
  onSelect: (id: string) => void;
  onEdit: (target: CustomAiPack | "new") => void;
  onChangePacks: (next: CustomAiPack[], resetActive?: boolean) => void;
}) {
  const t = useT();
  const push = useToasts((state) => state.push);
  const importRef = useRef<HTMLInputElement>(null);

  return (
    <Card>
      <div className="row" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
        <strong>{t("aiPacks.custom.heading")}</strong>
        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          <Button size="sm" variant="primary" icon={<Plus size={13} />} onClick={() => onEdit("new")}>
            {t("aiPacks.custom.new")}
          </Button>
          <Button size="sm" variant="ghost" icon={<Upload size={13} />} onClick={() => importRef.current?.click()}>
            {t("aiPacks.custom.import")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            icon={<Download size={13} />}
            disabled={customPacks.length === 0}
            onClick={() => {
              const blob = new Blob([exportCustomAiPacksJson(customPacks)], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const a = document.createElement("a");
              a.href = url;
              a.download = "omnioffice-ai-packs.json";
              a.click();
              URL.revokeObjectURL(url);
            }}
          >
            {t("aiPacks.custom.export")}
          </Button>
          <input
            ref={importRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            onChange={(e) => {
              const chosen = e.target.files?.[0];
              e.target.value = "";
              if (!chosen) return;
              void chosen.text().then((rawText) => {
                try {
                  onChangePacks(importCustomAiPacksJson(rawText));
                  push({ kind: "success", title: t("aiPacks.custom.imported") });
                } catch (err) {
                  reportError(err, t);
                }
              });
            }}
          />
        </div>
      </div>
      {customPacks.length === 0 ? (
        <p className="muted small mt-2">{t("aiPacks.custom.empty")}</p>
      ) : (
        <div className="flex flex-col gap-2 mt-2">
          {customPacks.map((cp) => (
            <div
              key={cp.id}
              className="flex items-center gap-2 p-2 rounded"
              style={{
                border: activeId === cp.id ? "1px solid var(--accent)" : "1px solid var(--border)",
              }}
            >
              <button type="button" className="flex-1 text-left" onClick={() => onSelect(cp.id)}>
                <div className="text-sm font-semibold">{cp.title}</div>
                {cp.description ? <div className="text-xs muted">{cp.description}</div> : null}
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("aiPacks.custom.edit")}
                onClick={() => onEdit(cp)}
              >
                <Pencil size={13} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("common.delete")}
                onClick={() => onChangePacks(deleteCustomAiPack(cp.id), activeId === cp.id)}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
