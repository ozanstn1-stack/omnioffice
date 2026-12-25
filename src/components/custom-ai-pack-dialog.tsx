import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { useT } from "../lib/i18n";
import type { FieldSpec, FieldType } from "../lib/ai-task-packs";
import type { CustomAiPack } from "../lib/custom-ai-packs";
import { Button } from "./ui";

const FIELD_NAME_EXAMPLE = "summary";

export function CustomAiPackDialog({
  initial,
  onSave,
  onClose,
}: {
  initial: CustomAiPack | null;
  onSave: (pack: CustomAiPack) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [title, setTitle] = useState(initial?.title ?? "");
  const [description, setDescription] = useState(initial?.description ?? "");
  const [prompt, setPrompt] = useState(initial?.prompt ?? "");
  const [fields, setFields] = useState<FieldSpec[]>(
    initial?.fields?.length ? initial.fields : [{ name: "summary", type: "string" }],
  );

  const valid =
    title.trim().length > 0 &&
    prompt.trim().length >= 5 &&
    fields.length > 0 &&
    fields.every((f) => /^[a-zA-Z_][a-zA-Z0-9_]{0,40}$/.test(f.name.trim()));

  return (
    <div
      className="palette-overlay"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="palette p-5 flex flex-col gap-3" role="dialog" aria-modal="true" style={{ maxWidth: 520 }}>
        <h3 className="font-semibold">
          {initial ? t("aiPacks.custom.edit") : t("aiPacks.custom.new")}
        </h3>
        <input
          className="input input-sm"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder={t("aiPacks.custom.titlePlaceholder")}
        />
        <input
          className="input input-sm"
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          placeholder={t("aiPacks.custom.descPlaceholder")}
        />
        <textarea
          className="input"
          rows={4}
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder={t("aiPacks.custom.promptPlaceholder")}
        />
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold">{t("aiPacks.custom.fields")}</span>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setFields((prev) => [...prev, { name: `field${prev.length + 1}`, type: "string" }])}
            >
              <Plus size={12} /> {t("aiPacks.custom.addField")}
            </Button>
          </div>
          {fields.map((field, idx) => (
            <div key={idx} className="flex items-center gap-2">
              <input
                className="input input-sm flex-1"
                value={field.name}
                placeholder={FIELD_NAME_EXAMPLE}
                onChange={(e) =>
                  setFields((prev) => prev.map((item, i) => (i === idx ? { ...item, name: e.target.value } : item)))
                }
              />
              <select
                className="input input-sm"
                style={{ width: 110 }}
                value={field.type}
                onChange={(e) => {
                  const type = e.target.value as FieldType;
                  setFields((prev) =>
                    prev.map((item, i) =>
                      i === idx
                        ? { name: item.name, type, ...(type === "array" ? { itemType: "string" as const } : {}) }
                        : item,
                    ),
                  );
                }}
              >
                <option value="string">{t("aiPacks.custom.typeString")}</option>
                <option value="number">{t("aiPacks.custom.typeNumber")}</option>
                <option value="array">{t("aiPacks.custom.typeArray")}</option>
              </select>
              <button
                type="button"
                className="icon-btn"
                disabled={fields.length <= 1}
                aria-label={t("common.delete")}
                onClick={() => setFields((prev) => prev.filter((_, i) => i !== idx))}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <Button size="sm" variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            size="sm"
            variant="primary"
            disabled={!valid}
            onClick={() => {
              onSave({
                id: initial?.id ?? `custom-${Date.now().toString(36)}`,
                title: title.trim(),
                description: description.trim(),
                prompt: prompt.trim(),
                fields: fields.map((f) => ({ ...f, name: f.name.trim() })),
              });
              onClose();
            }}
          >
            {t("common.save")}
          </Button>
        </div>
      </div>
    </div>
  );
}
