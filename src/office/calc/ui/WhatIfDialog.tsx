import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { Workbook } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import { computeDataTable1D, computeDataTable2D, evaluateScenarios, type Scenario, type WhatIfTable } from "../what-if";

function parseNumbers(raw: string): number[] {
  return raw
    .split(/[,;\s]+/)
    .map((part) => Number(part.trim()))
    .filter((num) => Number.isFinite(num));
}

/** What-If Analysis dialog (Scenario Manager + 1D/2D Data Table), bundled inside CalcDialogsBundle. */
export function WhatIfDialog({
  workbook,
  sheetIndex,
  defaultCell,
  onWriteTable,
  onClose,
}: {
  workbook: Workbook;
  sheetIndex: number;
  defaultCell: string;
  onWriteTable: (anchorCell: string, table: WhatIfTable) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [tab, setTab] = useState<"scenarios" | "table">("scenarios");
  const [scenarios, setScenarios] = useState<Scenario[]>([
    { id: "base", name: t("calc.whatIf.baseCase"), changingCells: [{ address: defaultCell, value: 100 }] },
  ]);
  const [resultCells, setResultCells] = useState(defaultCell);
  const [anchorCell, setAnchorCell] = useState("E1");
  const [tableMode, setTableMode] = useState<"1d" | "2d">("1d");
  const [formulaCell, setFormulaCell] = useState(defaultCell);
  const [rowInputCell, setRowInputCell] = useState(defaultCell);
  const [rowValuesRaw, setRowValuesRaw] = useState("10, 20, 30");
  const [colInputCell, setColInputCell] = useState("B1");
  const [colValuesRaw, setColValuesRaw] = useState("1, 2, 3");
  const [preview, setPreview] = useState<WhatIfTable | null>(null);

  const runPreview = () => {
    if (tab === "scenarios") {
      const outputs = resultCells
        .split(/[,;\s]+/)
        .map((c) => c.trim())
        .filter(Boolean);
      setPreview(evaluateScenarios(workbook, sheetIndex, scenarios, outputs));
      return;
    }
    const rVals = parseNumbers(rowValuesRaw);
    if (tableMode === "1d") {
      setPreview(computeDataTable1D(workbook, sheetIndex, formulaCell, rowInputCell, rVals));
    } else {
      const cVals = parseNumbers(colValuesRaw);
      setPreview(computeDataTable2D(workbook, sheetIndex, formulaCell, rowInputCell, rVals, colInputCell, cVals));
    }
  };

  const addScenario = () => {
    const idx = scenarios.length + 1;
    setScenarios((prev) => [
      ...prev,
      {
        id: `sc-${Date.now()}-${idx}`,
        name: `${t("calc.whatIf.scenario")} ${idx}`,
        changingCells: [{ address: defaultCell, value: 100 * idx }],
      },
    ]);
  };

  const updateScenarioName = (id: string, name: string) =>
    setScenarios((prev) => prev.map((s) => (s.id === id ? { ...s, name } : s)));

  const updateScenarioCell = (id: string, address: string, value: number) =>
    setScenarios((prev) => prev.map((s) => (s.id === id ? { ...s, changingCells: [{ address, value }] } : s)));

  return (
    <Dialog title={t("calc.whatIf.title")} onClose={onClose}>
      <div className="stack" data-testid="what-if-dialog">
        <div className="row" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "scenarios"}
            className={`btn ${tab === "scenarios" ? "btn-primary" : "btn-soft"}`}
            onClick={() => {
              setTab("scenarios");
              setPreview(null);
            }}
          >
            {t("calc.whatIf.scenariosTab")}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "table"}
            className={`btn ${tab === "table" ? "btn-primary" : "btn-soft"}`}
            onClick={() => {
              setTab("table");
              setPreview(null);
            }}
          >
            {t("calc.whatIf.dataTableTab")}
          </button>
        </div>

        {tab === "scenarios" ? (
          <div className="stack">
            <label className="field">
              <span>{t("calc.whatIf.resultCells")}</span>
              <input className="input" value={resultCells} onChange={(e) => setResultCells(e.target.value)} />
            </label>
            <div className="stack">
              {scenarios.map((scenario) => {
                const change = scenario.changingCells[0] ?? { address: defaultCell, value: 0 };
                return (
                  <div key={scenario.id} className="row" style={{ alignItems: "center", gap: 6 }}>
                    <input
                      className="input"
                      aria-label={t("calc.whatIf.scenarioName")}
                      value={scenario.name}
                      onChange={(e) => updateScenarioName(scenario.id, e.target.value)}
                    />
                    <input
                      className="input"
                      style={{ width: 68 }}
                      aria-label={t("calc.whatIf.changingCell")}
                      value={change.address}
                      onChange={(e) => updateScenarioCell(scenario.id, e.target.value, change.value)}
                    />
                    <input
                      type="number"
                      className="input"
                      style={{ width: 84 }}
                      aria-label={t("calc.whatIf.value")}
                      value={change.value}
                      onChange={(e) => updateScenarioCell(scenario.id, change.address, Number(e.target.value))}
                    />
                    {scenarios.length > 1 ? (
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={t("common.delete")}
                        onClick={() => setScenarios((prev) => prev.filter((item) => item.id !== scenario.id))}
                      >
                        <Trash2 size={13} />
                      </button>
                    ) : null}
                  </div>
                );
              })}
            </div>
            <button type="button" className="btn btn-soft" onClick={addScenario}>
              <Plus size={13} /> {t("calc.whatIf.addScenario")}
            </button>
          </div>
        ) : (
          <div className="stack">
            <div className="row">
              <button
                type="button"
                className={`btn ${tableMode === "1d" ? "btn-primary" : "btn-soft"}`}
                onClick={() => setTableMode("1d")}
              >
                {t("calc.whatIf.oneWay")}
              </button>
              <button
                type="button"
                className={`btn ${tableMode === "2d" ? "btn-primary" : "btn-soft"}`}
                onClick={() => setTableMode("2d")}
              >
                {t("calc.whatIf.twoWay")}
              </button>
            </div>
            <label className="field">
              <span>{t("calc.whatIf.formulaCell")}</span>
              <input className="input" value={formulaCell} onChange={(e) => setFormulaCell(e.target.value)} />
            </label>
            <div className="row">
              <label className="field" style={{ flex: 1 }}>
                <span>{t("calc.whatIf.rowInputCell")}</span>
                <input className="input" value={rowInputCell} onChange={(e) => setRowInputCell(e.target.value)} />
              </label>
              <label className="field" style={{ flex: 2 }}>
                <span>{t("calc.whatIf.valuesList")}</span>
                <input className="input" value={rowValuesRaw} onChange={(e) => setRowValuesRaw(e.target.value)} />
              </label>
            </div>
            {tableMode === "2d" ? (
              <div className="row">
                <label className="field" style={{ flex: 1 }}>
                  <span>{t("calc.whatIf.colInputCell")}</span>
                  <input className="input" value={colInputCell} onChange={(e) => setColInputCell(e.target.value)} />
                </label>
                <label className="field" style={{ flex: 2 }}>
                  <span>{t("calc.whatIf.valuesList")}</span>
                  <input className="input" value={colValuesRaw} onChange={(e) => setColValuesRaw(e.target.value)} />
                </label>
              </div>
            ) : null}
          </div>
        )}

        <label className="field">
          <span>{t("calc.whatIf.outputAnchor")}</span>
          <input className="input" value={anchorCell} onChange={(e) => setAnchorCell(e.target.value)} />
        </label>

        <div className="row">
          <button type="button" className="btn btn-soft" data-testid="what-if-preview" onClick={runPreview}>
            {t("calc.whatIf.preview")}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!preview}
            onClick={() => {
              if (preview) onWriteTable(anchorCell.trim().toUpperCase() || "E1", preview);
              onClose();
            }}
          >
            {t("calc.whatIf.writeToSheet")}
          </button>
        </div>

        {preview ? (
          <div style={{ maxHeight: 200, overflow: "auto" }}>
            <table className="pivot-grid" style={{ width: "100%" }}>
              <thead>
                <tr>
                  {preview.headers.map((h, i) => (
                    <th key={i} className="is-label">
                      {h}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {preview.rows.map((r, ri) => (
                  <tr key={ri}>
                    {r.map((cell, ci) => (
                      <td key={ci}>{String(cell)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : null}
      </div>
    </Dialog>
  );
}
