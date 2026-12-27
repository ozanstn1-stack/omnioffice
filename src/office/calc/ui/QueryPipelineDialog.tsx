/** Lazy Power Query Lite dialog for visual multi-step Calc table transforms. */
import { useMemo, useState } from "react";
import { Plus, Play, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import { uid } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import {
  runQueryPipeline,
  type AggKind,
  type FilterOp,
  type QueryStep,
  type QueryTable,
  type TrimCasing,
} from "../query-pipeline";

export function QueryPipelineDialog({
  source,
  onLoadSheet,
  onClose,
}: {
  source: QueryTable;
  onLoadSheet: (name: string, table: QueryTable) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [steps, setSteps] = useState<QueryStep[]>([]);
  const [sheetName, setSheetName] = useState(t("calc.queryDefaultSheet"));

  const preview = useMemo(() => runQueryPipeline(source, steps), [source, steps]);

  const addStep = (kind: QueryStep["kind"]) => {
    const id = uid();
    if (kind === "filter") setSteps([...steps, { id, kind, column: 0, op: "nonEmpty", value: "" }]);
    else if (kind === "sort") setSteps([...steps, { id, kind, column: 0, direction: "asc" }]);
    else if (kind === "dedupe") setSteps([...steps, { id, kind, columns: [] }]);
    else if (kind === "trimClean") setSteps([...steps, { id, kind, columns: [], casing: "keep" }]);
    else if (kind === "splitColumn") setSteps([...steps, { id, kind, column: 0, delimiter: " ", maxParts: 2 }]);
    else if (kind === "mergeColumns")
      setSteps([...steps, { id, kind, columns: [0], separator: " ", newHeader: "Merged" }]);
    else
      setSteps([...steps, { id, kind, groupBy: 0, valueColumn: Math.min(1, source.headers.length - 1), agg: "sum" }]);
  };

  const updateStep = (id: string, patch: Partial<QueryStep>) => {
    setSteps((prev) => prev.map((step) => (step.id === id ? ({ ...step, ...patch } as QueryStep) : step)));
  };

  return (
    <Dialog title={t("calc.queryTitle")} onClose={onClose}>
      <div className="flex flex-col gap-3" style={{ minWidth: "min(680px, 85vw)" }}>
        <div className="flex flex-wrap gap-1.5">
          {(["filter", "sort", "dedupe", "trimClean", "splitColumn", "mergeColumns", "groupAggregate"] as const).map(
            (kind) => (
              <button key={kind} type="button" className="btn btn-sm btn-soft" onClick={() => addStep(kind)}>
                <Plus size={12} /> {t(`calc.queryStep.${kind}`)}
              </button>
            ),
          )}
        </div>

        {steps.length === 0 ? (
          <p className="text-xs muted">{t("calc.queryEmpty")}</p>
        ) : (
          <ol className="flex flex-col gap-2">
            {steps.map((step, idx) => (
              <li key={step.id} className="flex flex-wrap items-center gap-2 text-xs p-2 rounded border">
                <span className="mono font-semibold">{idx + 1}.</span>
                <span className="font-medium">{t(`calc.queryStep.${step.kind}`)}</span>
                {step.kind === "filter" ? (
                  <>
                    <select
                      className="select select-sm"
                      value={step.op}
                      onChange={(e) => updateStep(step.id, { op: e.target.value as FilterOp })}
                    >
                      {(["nonEmpty", "eq", "neq", "contains", "startsWith", "gt", "lt"] as const).map((op) => (
                        <option key={op} value={op}>
                          {op}
                        </option>
                      ))}
                    </select>
                    <input
                      className="input input-sm"
                      value={step.value}
                      onChange={(e) => updateStep(step.id, { value: e.target.value })}
                    />
                  </>
                ) : null}
                {step.kind === "sort" ? (
                  <select
                    className="select select-sm"
                    value={step.direction}
                    onChange={(e) => updateStep(step.id, { direction: e.target.value as "asc" | "desc" })}
                  >
                    <option value="asc">{t("calc.queryAsc")}</option>
                    <option value="desc">{t("calc.queryDesc")}</option>
                  </select>
                ) : null}
                {step.kind === "trimClean" ? (
                  <select
                    className="select select-sm"
                    value={step.casing}
                    onChange={(e) => updateStep(step.id, { casing: e.target.value as TrimCasing })}
                  >
                    {(["keep", "upper", "lower", "title"] as const).map((c) => (
                      <option key={c} value={c}>
                        {c}
                      </option>
                    ))}
                  </select>
                ) : null}
                {step.kind === "groupAggregate" ? (
                  <select
                    className="select select-sm"
                    value={step.agg}
                    onChange={(e) => updateStep(step.id, { agg: e.target.value as AggKind })}
                  >
                    {(["count", "sum", "avg", "min", "max"] as const).map((agg) => (
                      <option key={agg} value={agg}>
                        {agg}
                      </option>
                    ))}
                  </select>
                ) : null}
                <button
                  type="button"
                  className="icon-btn ml-auto"
                  aria-label={t("common.remove")}
                  onClick={() => setSteps((prev) => prev.filter((item) => item.id !== step.id))}
                >
                  <Trash2 size={12} />
                </button>
              </li>
            ))}
          </ol>
        )}

        <div className="overflow-auto border rounded" style={{ maxHeight: 220 }}>
          <table className="table text-xs">
            <thead>
              <tr>
                {preview.headers.map((header, i) => (
                  <th key={i}>{header}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {preview.rows.slice(0, 25).map((row, rIdx) => (
                <tr key={rIdx}>
                  {row.map((cell, cIdx) => (
                    <td key={cIdx}>{cell}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <input
            type="text"
            className="input input-sm"
            value={sheetName}
            onChange={(e) => setSheetName(e.target.value)}
          />
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={() => {
              onLoadSheet(sheetName.trim() || t("calc.queryDefaultSheet"), preview);
              onClose();
            }}
          >
            <Play size={13} /> {t("calc.queryLoadSheet")}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
