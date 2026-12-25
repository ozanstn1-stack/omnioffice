import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { Workbook } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import {
  consolidateRanges,
  type ConsolidateMode,
  type ConsolidateOp,
  type ConsolidateResult,
  type ConsolidateSource,
} from "../consolidate";

export function ConsolidateDialog({
  workbook,
  currentSheet,
  defaultRange,
  onApply,
  onClose,
}: {
  workbook: Workbook;
  currentSheet: string;
  defaultRange: string;
  onApply: (result: ConsolidateResult, target: "newSheet" | "activeCell") => void;
  onClose: () => void;
}) {
  const t = useT();
  const [op, setOp] = useState<ConsolidateOp>("sum");
  const [mode, setMode] = useState<ConsolidateMode>("position");
  const [target, setTarget] = useState<"newSheet" | "activeCell">("newSheet");
  const [sources, setSources] = useState<ConsolidateSource[]>([
    { sheetName: currentSheet, range: defaultRange || "A1:C5" },
  ]);
  const [preview, setPreview] = useState<ConsolidateResult | null>(null);

  const runPreview = () => {
    setPreview(consolidateRanges(workbook, { op, mode, sources }));
  };

  return (
    <Dialog title={t("calc.consolidate.title")} onClose={onClose} wide>
      <div className="stack" data-testid="calc-consolidate-dialog">
        <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr 1fr" }}>
          <label className="field">
            <span>{t("calc.consolidate.operation")}</span>
            <select className="input input-sm" value={op} onChange={(e) => setOp(e.target.value as ConsolidateOp)}>
              <option value="sum">{t("calc.consolidate.opSum")}</option>
              <option value="average">{t("calc.consolidate.opAvg")}</option>
              <option value="count">{t("calc.consolidate.opCount")}</option>
              <option value="min">{t("calc.consolidate.opMin")}</option>
              <option value="max">{t("calc.consolidate.opMax")}</option>
            </select>
          </label>
          <label className="field">
            <span>{t("calc.consolidate.mode")}</span>
            <select
              className="input input-sm"
              value={mode}
              onChange={(e) => setMode(e.target.value as ConsolidateMode)}
            >
              <option value="position">{t("calc.consolidate.modePosition")}</option>
              <option value="byLabels">{t("calc.consolidate.modeLabels")}</option>
            </select>
          </label>
          <label className="field">
            <span>{t("calc.consolidate.target")}</span>
            <select
              className="input input-sm"
              value={target}
              onChange={(e) => setTarget(e.target.value as "newSheet" | "activeCell")}
            >
              <option value="newSheet">{t("calc.consolidate.targetNewSheet")}</option>
              <option value="activeCell">{t("calc.consolidate.targetActiveCell")}</option>
            </select>
          </label>
        </div>

        <div className="stack" style={{ gap: 6 }}>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
            <strong className="small">{t("calc.consolidate.sources")}</strong>
            <button
              type="button"
              className="btn btn-sm btn-soft"
              onClick={() =>
                setSources((prev) => [...prev, { sheetName: currentSheet, range: defaultRange || "A1:C5" }])
              }
            >
              <Plus size={12} /> {t("calc.consolidate.addSource")}
            </button>
          </div>
          {sources.map((src, idx) => (
            <div key={idx} className="row" style={{ gap: 6, alignItems: "center" }}>
              <select
                className="input input-sm"
                aria-label={t("calc.consolidate.sourceSheet")}
                value={src.sheetName}
                onChange={(e) =>
                  setSources((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, sheetName: e.target.value } : item)),
                  )
                }
              >
                {workbook.sheets.map((s) => (
                  <option key={s.name} value={s.name}>
                    {s.name}
                  </option>
                ))}
              </select>
              <input
                className="input input-sm"
                aria-label={t("calc.consolidate.sourceRange")}
                value={src.range}
                placeholder="A1:C5"
                onChange={(e) =>
                  setSources((prev) => prev.map((item, i) => (i === idx ? { ...item, range: e.target.value } : item)))
                }
              />
              <button
                type="button"
                className="icon-btn"
                aria-label={t("common.remove")}
                disabled={sources.length <= 1}
                onClick={() => setSources((prev) => prev.filter((_, i) => i !== idx))}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>

        {preview ? (
          <div className="card-soft p-2 text-xs">
            <p className="muted">
              {t("calc.consolidate.previewSummary", {
                sources: preview.sourceCount,
                rows: preview.rows,
                cols: preview.cols,
              })}
            </p>
          </div>
        ) : null}

        <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
          <button type="button" className="btn btn-sm btn-soft" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-sm btn-soft" onClick={runPreview}>
            {t("calc.preview")}
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            onClick={() => {
              const result = consolidateRanges(workbook, { op, mode, sources });
              onApply(result, target);
              onClose();
            }}
          >
            {t("common.apply")}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
export default ConsolidateDialog;
