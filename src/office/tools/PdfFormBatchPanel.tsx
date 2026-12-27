/** Lazy panel for batch filling an AcroForm PDF template from CSV into a ZIP archive. */
import { useMemo, useState } from "react";
import { FileSpreadsheet, FolderArchive, Play } from "lucide-react";
import { call } from "../../lib/typed-call";
import { fileBaseName } from "../../lib/format";
import { pickDocumentToken, pickSaveToken } from "../../lib/file-tokens";
import { useT } from "../../lib/i18n";
import { pickFileBytes } from "../../lib/mobile";
import { reportError, useToasts } from "../../lib/store";
import { parseCsv } from "./data";

export function PdfFormBatchPanel() {
  const t = useT();
  const [templatePath, setTemplatePath] = useState("");
  const [fieldNames, setFieldNames] = useState<string[]>([]);
  const [csvText, setCsvText] = useState("");
  const [mapping, setMapping] = useState<Record<string, string>>({});
  const [filenameCol, setFilenameCol] = useState("");
  const [passwordCol, setPasswordCol] = useState("");
  const [defaultPassword, setDefaultPassword] = useState("");
  const [flatten, setFlatten] = useState(true);
  const [busy, setBusy] = useState(false);

  const parsed = useMemo(() => (csvText.trim() ? parseCsv(csvText) : { columns: [], rows: [] }), [csvText]);

  const autoMap = (fields: string[], columns: string[]) => {
    const next: Record<string, string> = {};
    for (const field of fields) {
      const hit = columns.find((col) => col.trim().toLowerCase() === field.trim().toLowerCase());
      if (hit) next[field] = hit;
    }
    setMapping(next);
  };

  const pickTemplate = async () => {
    try {
      const picked = await pickDocumentToken(["pdf"]).catch(() => null);
      if (!picked) return;
      setTemplatePath(picked.token);
      const listed = await call((c) => c.pdfListFormFields(picked.token, null)).catch(() => []);
      const names = listed.map((item) => item.name);
      setFieldNames(names);
      if (parsed.columns.length) autoMap(names, parsed.columns);
    } catch (error) {
      reportError(error, t);
    }
  };

  const loadCsvFile = async () => {
    try {
      const file = await pickFileBytes({
        name: "CSV",
        extensions: ["csv", "txt"],
        mimeTypes: ["text/csv", "text/plain"],
      });
      if (!file) return;
      const text = new TextDecoder("utf-8").decode(file.bytes);
      setCsvText(text);
      const info = parseCsv(text);
      if (fieldNames.length) autoMap(fieldNames, info.columns);
    } catch (error) {
      reportError(error, t);
    }
  };

  const runBatch = async () => {
    if (!templatePath || parsed.rows.length === 0) return;
    const base = fileBaseName(templatePath).replace(/\.pdf$/i, "");
    const target = await pickSaveToken(`${base}-batch.zip`, ["zip"]).catch(() => null);
    if (!target) return;
    setBusy(true);
    try {
      const colIndex = new Map(parsed.columns.map((c, idx) => [c, idx]));
      const rows = parsed.rows.map((cells) => {
        const values = Object.entries(mapping)
          .filter(([, col]) => col && colIndex.has(col))
          .map(([name, col]) => ({
            name,
            value: cells[colIndex.get(col)!] ?? "",
            values: [],
          }));
        const outName = filenameCol && colIndex.has(filenameCol) ? (cells[colIndex.get(filenameCol)!] ?? "") : "";
        const openPassword = passwordCol && colIndex.has(passwordCol) ? (cells[colIndex.get(passwordCol)!] ?? "") : "";
        return {
          outputName: outName.trim() || null,
          values,
          openPassword: openPassword.trim() || null,
        };
      });
      const report = await call((c) =>
        c.pdfFillFormBatch({
          input: templatePath,
          output: { path: target.token, overwrite: "replace" },
          password: null,
          rows,
          options: {
            flatten,
            defaultOpenPassword: defaultPassword.trim() || null,
            filenamePrefix: base || "form",
          },
        }),
      );
      useToasts.getState().push({
        kind: report.failedRows.length ? "info" : "success",
        title: t("forms.batchDone", { count: report.filledCount, total: report.totalRows }),
        detail: report.outputPath || target.name,
      });
    } catch (error) {
      reportError(error, t);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="card flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" className="btn btn-soft" onClick={() => void pickTemplate()}>
          <FolderArchive size={15} /> {t("forms.pickPdf")}
        </button>
        <button type="button" className="btn btn-soft" onClick={() => void loadCsvFile()}>
          <FileSpreadsheet size={15} /> {t("forms.batchLoadCsv")}
        </button>
        <span className="mono text-xs muted">{templatePath ? fileBaseName(templatePath) : t("forms.noPdf")}</span>
      </div>

      <label className="flex flex-col gap-1 text-xs">
        <span className="muted">{t("forms.batchCsvLabel")}</span>
        <textarea
          className="textarea mono"
          rows={5}
          value={csvText}
          placeholder={t("forms.batchCsvPlaceholder")}
          onChange={(event) => {
            const next = event.target.value;
            setCsvText(next);
            const info = next.trim() ? parseCsv(next) : { columns: [], rows: [] };
            if (fieldNames.length && info.columns.length) autoMap(fieldNames, info.columns);
          }}
        />
      </label>

      {fieldNames.length > 0 && parsed.columns.length > 0 ? (
        <div className="grid gap-2" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))" }}>
          {fieldNames.map((field) => (
            <label key={field} className="flex flex-col gap-1 text-xs">
              <span className="mono">{field}</span>
              <select
                className="select"
                value={mapping[field] ?? ""}
                onChange={(event) => setMapping((prev) => ({ ...prev, [field]: event.target.value }))}
              >
                <option value="">{t("forms.batchSkipField")}</option>
                {parsed.columns.map((col) => (
                  <option key={col} value={col}>
                    {col}
                  </option>
                ))}
              </select>
            </label>
          ))}
        </div>
      ) : null}

      <div className="grid gap-3" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(200px, 1fr))" }}>
        <label className="flex flex-col gap-1 text-xs">
          <span className="muted">{t("forms.batchFilenameCol")}</span>
          <select className="select" value={filenameCol} onChange={(event) => setFilenameCol(event.target.value)}>
            <option value="">{t("forms.batchAutoName")}</option>
            {parsed.columns.map((col) => (
              <option key={col} value={col}>
                {col}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span className="muted">{t("forms.batchPasswordCol")}</span>
          <select className="select" value={passwordCol} onChange={(event) => setPasswordCol(event.target.value)}>
            <option value="">{t("forms.batchNoPasswordCol")}</option>
            {parsed.columns.map((col) => (
              <option key={col} value={col}>
                {col}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span className="muted">{t("forms.batchDefaultPassword")}</span>
          <input
            type="password"
            className="input"
            value={defaultPassword}
            onChange={(event) => setDefaultPassword(event.target.value)}
          />
        </label>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <label className="checkbox">
          <input type="checkbox" checked={flatten} onChange={(event) => setFlatten(event.target.checked)} />
          <span>{t("forms.batchFlatten")}</span>
        </label>
        <button
          type="button"
          className="btn btn-primary"
          disabled={!templatePath || parsed.rows.length === 0 || busy}
          onClick={() => void runBatch()}
        >
          <Play size={14} /> {t("forms.batchRun", { count: parsed.rows.length })}
        </button>
      </div>
    </div>
  );
}
