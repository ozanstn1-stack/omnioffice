import { useState } from "react";
import { useT } from "../../../lib/i18n";
import { Dialog } from "../../office-ui";
import { solveGoalSeek, type GoalSeekResult } from "../goal-seek";

/** Goal Seek (Hedef Ara) modal dialog bundled inside CalcDialogsBundle. */
export function GoalSeekDialog({
  defaultTargetCell,
  defaultChangingCell,
  onRun,
  onApply,
  onClose,
}: {
  defaultTargetCell: string;
  defaultChangingCell: string;
  onRun: (targetCell: string, targetValue: number, changingCell: string) => GoalSeekResult;
  onApply: (changingCell: string, value: number) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [targetCell, setTargetCell] = useState(defaultTargetCell);
  const [targetValue, setTargetValue] = useState("0");
  const [changingCell, setChangingCell] = useState(defaultChangingCell);
  const [result, setResult] = useState<GoalSeekResult | null>(null);

  const run = () => {
    const num = Number(targetValue.replace(",", "."));
    if (!Number.isFinite(num)) {
      setResult(solveGoalSeek({ initialValue: NaN, targetValue: NaN, evaluate: () => NaN }));
      return;
    }
    setResult(onRun(targetCell.trim().toUpperCase(), num, changingCell.trim().toUpperCase()));
  };

  return (
    <Dialog title={t("calc.goalSeek.title")} onClose={onClose}>
      <div className="flex flex-col gap-3">
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.goalSeek.targetCell")}</span>
          <input className="input input-sm" value={targetCell} onChange={(e) => setTargetCell(e.target.value)} />
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.goalSeek.targetValue")}</span>
          <input className="input input-sm" value={targetValue} onChange={(e) => setTargetValue(e.target.value)} />
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.goalSeek.changingCell")}</span>
          <input className="input input-sm" value={changingCell} onChange={(e) => setChangingCell(e.target.value)} />
        </label>

        {result ? (
          <div className="card-soft p-2.5 text-xs">
            {result.converged ? (
              <p style={{ color: "var(--ok)" }}>
                {t("calc.goalSeek.converged", {
                  value: Number(result.value.toFixed(6)),
                  iterations: result.iterations,
                })}
              </p>
            ) : (
              <p style={{ color: "var(--danger)" }}>
                {t("calc.goalSeek.failed", { reason: result.error ?? "unknown" })}
              </p>
            )}
          </div>
        ) : null}

        <div className="flex items-center justify-end gap-2 pt-1">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-sm" onClick={run}>
            {t("calc.goalSeek.run")}
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={!result || !result.converged}
            onClick={() => {
              if (result?.converged) {
                onApply(changingCell.trim().toUpperCase(), result.value);
                onClose();
              }
            }}
          >
            {t("common.apply")}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
