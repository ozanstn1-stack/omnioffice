import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import { Dialog } from "../../office-ui";
import type { SolverGoal, SolverResult } from "../solver";

export interface SolverVariableSpec {
  id: string;
  address: string;
  min: string;
  max: string;
}

export interface SolverConstraintSpec {
  id: string;
  cell: string;
  op: "<=" | ">=" | "=";
  rhs: string;
}

export interface SolverDialogParams {
  objectiveCell: string;
  goal: SolverGoal;
  targetValue: number;
  variables: Array<{ address: string; min?: number; max?: number }>;
  constraints: Array<{ cell: string; op: "<=" | ">=" | "="; rhs: number }>;
}

const EXAMPLE_VAR = "A1";
const EXAMPLE_CONSTR = "B1";
const CONSTRAINT_OPS: Array<{ value: "<=" | ">=" | "="; label: string }> = [
  { value: "<=", label: "\u2264" },
  { value: ">=", label: "\u2265" },
  { value: "=", label: "=" },
];

export function SolverDialog({
  defaultCell,
  onRun,
  onApply,
  onClose,
}: {
  defaultCell: string;
  onRun: (params: SolverDialogParams) => SolverResult;
  onApply: (
    values: Record<string, number>,
    options?: { generateReport: boolean; params: SolverDialogParams; result: SolverResult },
  ) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [objectiveCell, setObjectiveCell] = useState(defaultCell);
  const [goal, setGoal] = useState<SolverGoal>("max");
  const [targetValue, setTargetValue] = useState("0");
  const [variables, setVariables] = useState<SolverVariableSpec[]>([
    { id: "v1", address: defaultCell, min: "", max: "" },
  ]);
  const [constraints, setConstraints] = useState<SolverConstraintSpec[]>([]);
  const [result, setResult] = useState<SolverResult | null>(null);
  const [lastParams, setLastParams] = useState<SolverDialogParams | null>(null);
  const [generateReport, setGenerateReport] = useState(true);

  const parseOptNum = (raw: string): number | undefined => {
    const trimmed = raw.trim().replace(",", ".");
    if (!trimmed) return undefined;
    const n = Number(trimmed);
    return Number.isFinite(n) ? n : undefined;
  };

  const run = () => {
    const tv = Number(targetValue.replace(",", "."));
    const parsedVars = variables
      .map((v) => ({ address: v.address.trim().toUpperCase(), min: parseOptNum(v.min), max: parseOptNum(v.max) }))
      .filter((v) => Boolean(v.address));
    const parsedConstraints = constraints
      .map((c) => ({ cell: c.cell.trim().toUpperCase(), op: c.op, rhs: Number(c.rhs.replace(",", ".")) }))
      .filter((c) => Boolean(c.cell) && Number.isFinite(c.rhs));
    const nextParams: SolverDialogParams = {
      objectiveCell: objectiveCell.trim().toUpperCase(),
      goal,
      targetValue: Number.isFinite(tv) ? tv : 0,
      variables: parsedVars,
      constraints: parsedConstraints,
    };
    setLastParams(nextParams);
    setResult(onRun(nextParams));
  };

  return (
    <Dialog title={t("calc.solver.title")} onClose={onClose}>
      <div className="flex flex-col gap-3" data-testid="calc-solver-dialog">
        <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr" }}>
          <label className="flex flex-col gap-1 text-xs">
            <span>{t("calc.solver.objectiveCell")}</span>
            <input
              className="input input-sm"
              value={objectiveCell}
              onChange={(e) => setObjectiveCell(e.target.value)}
            />
          </label>
          <label className="flex flex-col gap-1 text-xs">
            <span>{t("calc.solver.goal")}</span>
            <select className="input input-sm" value={goal} onChange={(e) => setGoal(e.target.value as SolverGoal)}>
              <option value="max">{t("calc.solver.goalMax")}</option>
              <option value="min">{t("calc.solver.goalMin")}</option>
              <option value="value">{t("calc.solver.goalValue")}</option>
            </select>
          </label>
        </div>

        {goal === "value" ? (
          <label className="flex flex-col gap-1 text-xs">
            <span>{t("calc.solver.targetValue")}</span>
            <input className="input input-sm" value={targetValue} onChange={(e) => setTargetValue(e.target.value)} />
          </label>
        ) : null}

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold">{t("calc.solver.variables")}</span>
            <button
              type="button"
              className="btn btn-sm btn-soft"
              onClick={() =>
                setVariables((prev) => [...prev, { id: `v${Date.now()}${prev.length}`, address: "", min: "", max: "" }])
              }
            >
              <Plus size={12} /> {t("calc.solver.addVariable")}
            </button>
          </div>
          {variables.map((v, idx) => (
            <div key={v.id} className="flex items-center gap-1.5">
              <input
                className="input input-sm"
                placeholder={EXAMPLE_VAR}
                aria-label={t("calc.solver.variableCell")}
                value={v.address}
                onChange={(e) =>
                  setVariables((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, address: e.target.value } : item)),
                  )
                }
              />
              <input
                className="input input-sm"
                placeholder={t("calc.solver.min")}
                aria-label={t("calc.solver.min")}
                value={v.min}
                onChange={(e) =>
                  setVariables((prev) => prev.map((item, i) => (i === idx ? { ...item, min: e.target.value } : item)))
                }
              />
              <input
                className="input input-sm"
                placeholder={t("calc.solver.max")}
                aria-label={t("calc.solver.max")}
                value={v.max}
                onChange={(e) =>
                  setVariables((prev) => prev.map((item, i) => (i === idx ? { ...item, max: e.target.value } : item)))
                }
              />
              <button
                type="button"
                className="icon-btn"
                aria-label={t("common.delete")}
                disabled={variables.length <= 1}
                onClick={() => setVariables((prev) => prev.filter((_, i) => i !== idx))}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold">{t("calc.solver.constraints")}</span>
            <button
              type="button"
              className="btn btn-sm btn-soft"
              onClick={() =>
                setConstraints((prev) => [
                  ...prev,
                  { id: `c${Date.now()}${prev.length}`, cell: "", op: "<=", rhs: "0" },
                ])
              }
            >
              <Plus size={12} /> {t("calc.solver.addConstraint")}
            </button>
          </div>
          {constraints.map((c, idx) => (
            <div key={c.id} className="flex items-center gap-1.5">
              <input
                className="input input-sm"
                placeholder={EXAMPLE_CONSTR}
                aria-label={t("calc.solver.constraintCell")}
                value={c.cell}
                onChange={(e) =>
                  setConstraints((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, cell: e.target.value } : item)),
                  )
                }
              />
              <select
                className="input input-sm"
                style={{ width: 68 }}
                value={c.op}
                onChange={(e) =>
                  setConstraints((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, op: e.target.value as "<=" | ">=" | "=" } : item)),
                  )
                }
              >
                {CONSTRAINT_OPS.map((op) => (
                  <option key={op.value} value={op.value}>
                    {op.label}
                  </option>
                ))}
              </select>
              <input
                className="input input-sm"
                value={c.rhs}
                aria-label={t("calc.solver.rhs")}
                onChange={(e) =>
                  setConstraints((prev) => prev.map((item, i) => (i === idx ? { ...item, rhs: e.target.value } : item)))
                }
              />
              <button
                type="button"
                className="icon-btn"
                aria-label={t("common.delete")}
                onClick={() => setConstraints((prev) => prev.filter((_, i) => i !== idx))}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>

        {result ? (
          <div className="card-soft p-2.5 text-xs flex flex-col gap-1.5">
            <p style={{ color: result.converged ? "var(--ok)" : "var(--danger)" }}>
              {result.converged
                ? t("calc.solver.converged", {
                    value: Number.isFinite(result.objective) ? Number(result.objective.toFixed(6)) : "NaN",
                    iterations: result.iterations,
                  })
                : t("calc.solver.failed", { reason: result.error ?? `violation=${result.maxViolation.toFixed(4)}` })}
            </p>
            <label className="check">
              <input type="checkbox" checked={generateReport} onChange={(e) => setGenerateReport(e.target.checked)} />
              {t("calc.solver.generateReport")}
            </label>
          </div>
        ) : null}

        <div className="flex items-center justify-end gap-2 pt-1">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-sm" onClick={run}>
            {t("calc.solver.run")}
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={!result || !Number.isFinite(result.objective)}
            onClick={() => {
              if (result) {
                onApply(result.values, lastParams ? { generateReport, params: lastParams, result } : undefined);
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
