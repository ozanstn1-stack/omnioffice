import { useState } from "react";
import { Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { NamedRange } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import { isValidDefinedName } from "../defined-name";
import { evaluateFormula } from "../formula";
import { isError, toText } from "../scalars";

const LAMBDA_PRESETS: Array<{ name: string; params: string; body: string; sample: string }> = [
  { name: "KDV_EKLE", params: "tutar, oran", body: "tutar*(1+oran)", sample: "100, 0.2" },
  { name: "YUZDE_DEGISIM", params: "eski, yeni", body: "IF(eski=0,0,(yeni-eski)/eski)", sample: "80, 100" },
  { name: "MARJ_ORAN", params: "maliyet, satis", body: "IF(satis=0,0,(satis-maliyet)/satis)", sample: "60, 100" },
];

function isLambdaDef(definition: string): boolean {
  return /^=?\s*LAMBDA\s*\(/i.test(definition.trim());
}

/**
 * Workbook- and sheet-scoped Name & LAMBDA Manager.
 */
export function NameManagerDialog({
  names,
  currentSheet,
  selection,
  onClose,
  onChange,
}: {
  names: NamedRange[];
  currentSheet: string;
  selection: string;
  onClose: () => void;
  onChange: (names: NamedRange[]) => void;
}) {
  const t = useT();
  const [kind, setKind] = useState<"range" | "lambda">("range");
  const [entryName, setEntryName] = useState("");
  const [entryTarget, setEntryTarget] = useState(selection);
  const [lambdaParams, setLambdaParams] = useState("x");
  const [lambdaBody, setLambdaBody] = useState("x*2");
  const [entryScope, setEntryScope] = useState<"workbook" | "sheet">("workbook");
  const [testName, setTestName] = useState("");
  const [testArgs, setTestArgs] = useState("");
  const [testOutput, setTestOutput] = useState<string | null>(null);

  const problem =
    entryName.trim() === ""
      ? t("calc.nameRequired")
      : !isValidDefinedName(entryName.trim())
        ? t("calc.nameInvalid")
        : "";

  const buildDefinition = () => {
    if (kind === "range") return entryTarget.trim();
    const cleanedParams = lambdaParams
      .split(",")
      .map((p) => p.trim())
      .filter(Boolean);
    const body = lambdaBody.trim();
    return cleanedParams.length > 0 ? `=LAMBDA(${cleanedParams.join(", ")}, ${body})` : `=LAMBDA(${body})`;
  };

  const save = () => {
    if (problem) return;
    const next: NamedRange = {
      name: entryName.trim().toUpperCase(),
      definition: buildDefinition(),
      sheet: entryScope === "sheet" ? currentSheet : null,
    };
    const without = names.filter((entry) => !(entry.name === next.name && entry.sheet === next.sheet));
    onChange([...without, next]);
    setEntryName("");
  };

  const runTest = (targetName: string, rawArgs: string) => {
    const map: Record<string, NamedRange> = {};
    for (const entry of names) map[entry.name.toUpperCase()] = entry;
    const res = evaluateFormula(`=${targetName}(${rawArgs})`, {
      currentSheet,
      sheetNames: [currentSheet],
      names: map,
      getValue: () => "",
    });
    setTestOutput(isError(res) ? res.code : toText(res));
  };

  return (
    <Dialog title={t("calc.nameManager")} onClose={onClose} wide>
      <div className="stack" data-testid="name-manager-dialog" style={{ gap: 10 }}>
        <div className="row wrap" style={{ gap: 6 }}>
          <button
            type="button"
            className={`btn btn-sm ${kind === "range" ? "btn-primary" : "btn-soft"}`}
            onClick={() => setKind("range")}
          >
            {t("calc.nameKindRange")}
          </button>
          <button
            type="button"
            className={`btn btn-sm ${kind === "lambda" ? "btn-primary" : "btn-soft"}`}
            onClick={() => setKind("lambda")}
          >
            {t("calc.nameKindLambda")}
          </button>
          {kind === "lambda" ? (
            <div className="row wrap" style={{ gap: 4, marginLeft: "auto" }}>
              {LAMBDA_PRESETS.map((preset) => (
                <button
                  key={preset.name}
                  type="button"
                  className="btn btn-sm btn-soft"
                  onClick={() => {
                    setEntryName(preset.name);
                    setLambdaParams(preset.params);
                    setLambdaBody(preset.body);
                    setTestName(preset.name);
                    setTestArgs(preset.sample);
                  }}
                >
                  {preset.name}
                </button>
              ))}
            </div>
          ) : null}
        </div>

        <div className="row wrap" style={{ gap: 8, alignItems: "center" }}>
          <input
            className="input input-sm"
            value={entryName}
            placeholder={t("calc.namePlaceholder")}
            onChange={(event) => setEntryName(event.target.value)}
          />
          {kind === "range" ? (
            <input
              className="input input-sm"
              value={entryTarget}
              placeholder={t("calc.nameTarget")}
              onChange={(event) => setEntryTarget(event.target.value)}
            />
          ) : (
            <>
              <input
                className="input input-sm"
                aria-label={t("calc.lambdaParams")}
                value={lambdaParams}
                placeholder={t("calc.lambdaParams")}
                onChange={(event) => setLambdaParams(event.target.value)}
              />
              <input
                className="input input-sm"
                style={{ flex: 1 }}
                aria-label={t("calc.lambdaBody")}
                value={lambdaBody}
                placeholder={t("calc.lambdaBody")}
                onChange={(event) => setLambdaBody(event.target.value)}
              />
            </>
          )}
          <label className="check">
            <input
              type="checkbox"
              checked={entryScope === "sheet"}
              onChange={(event) => setEntryScope(event.target.checked ? "sheet" : "workbook")}
            />
            {t("calc.nameThisSheetOnly")}
          </label>
          <button type="button" className="btn btn-sm btn-primary" onClick={save} disabled={problem !== ""}>
            {t("common.add")}
          </button>
        </div>
        {problem ? <p className="muted small">{problem}</p> : null}

        <table className="data-table">
          <thead>
            <tr>
              <th>{t("calc.nameColumn")}</th>
              <th>{t("calc.nameKind")}</th>
              <th>{t("calc.nameTarget")}</th>
              <th>{t("calc.nameScope")}</th>
              <th>
                <span className="sr-only">{t("common.actions")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {names.length === 0 ? (
              <tr>
                <td colSpan={5} className="muted">
                  {t("calc.noNames")}
                </td>
              </tr>
            ) : null}
            {names.map((entry) => {
              const isLam = isLambdaDef(entry.definition);
              return (
                <tr key={`${entry.sheet ?? ""}:${entry.name}`}>
                  <td>
                    <input
                      className="input input-sm"
                      aria-label={t("calc.nameColumn")}
                      defaultValue={entry.name}
                      onBlur={(event) => {
                        const next = event.target.value.trim().toUpperCase();
                        if (!isValidDefinedName(next) || next === entry.name) return;
                        onChange(
                          names.map((candidate) => (candidate === entry ? { ...candidate, name: next } : candidate)),
                        );
                      }}
                    />
                  </td>
                  <td>
                    <span className="badge">{isLam ? t("calc.nameKindLambda") : t("calc.nameKindRange")}</span>
                  </td>
                  <td>
                    <input
                      className="input input-sm"
                      aria-label={t("calc.nameTarget")}
                      defaultValue={entry.definition}
                      onBlur={(event) =>
                        onChange(
                          names.map((candidate) =>
                            candidate === entry ? { ...candidate, definition: event.target.value.trim() } : candidate,
                          ),
                        )
                      }
                    />
                  </td>
                  <td className="muted">{entry.sheet ?? t("calc.nameWorkbookScope")}</td>
                  <td className="row" style={{ gap: 4 }}>
                    {isLam ? (
                      <button
                        type="button"
                        className="btn btn-sm btn-soft"
                        onClick={() => {
                          setTestName(entry.name);
                          setTestOutput(null);
                        }}
                      >
                        {t("calc.lambdaTestBtn")}
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={t("common.remove")}
                      onClick={() => onChange(names.filter((candidate) => candidate !== entry))}
                    >
                      <Trash2 size={13} />
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>

        {testName ? (
          <div className="card-soft p-2.5 row wrap" style={{ gap: 6, alignItems: "center" }}>
            <strong className="small">{`=${testName}(`}</strong>
            <input
              className="input input-sm"
              style={{ maxWidth: 160 }}
              aria-label={t("calc.lambdaTestArgs")}
              value={testArgs}
              placeholder="100, 0.2"
              onChange={(e) => setTestArgs(e.target.value)}
            />
            <strong className="small">{")"}</strong>
            <button type="button" className="btn btn-sm btn-primary" onClick={() => runTest(testName, testArgs)}>
              {t("calc.lambdaRunTest")}
            </button>
            {testOutput !== null ? (
              <span className="small" data-testid="lambda-test-output">
                {`= ${testOutput}`}
              </span>
            ) : null}
          </div>
        ) : null}
      </div>
    </Dialog>
  );
}

export { isValidDefinedName };
