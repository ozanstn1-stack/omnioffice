import { useState } from "react";
import { pickDirectoryToken, pickDocumentToken } from "../lib/file-tokens";
import { ChevronLeft, ChevronRight, Eye, FileSpreadsheet, FileText, Play } from "lucide-react";
import { Badge, Button, Card, Field, Segmented, TextInput } from "../components/ui";
import { Screen } from "../components/layout";
import { useT } from "../lib/i18n";
import { reportError, useToasts } from "../lib/store";
import { mailMerge, mailMergePreview, type MailMergePreviewResult, type MailMergeReport } from "../lib/office-api";

/**
 * Address mail merge: a Writer template with `{{alan}}` placeholders plus a CSV
 * of recipients produces one document per row (PDF or DOCX), with live row preview.
 */
export function MailMerge() {
  const t = useT();
  const [template, setTemplate] = useState("");
  const [data, setData] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const [format, setFormat] = useState<"pdf" | "docx">("pdf");
  const [nameField, setNameField] = useState("");
  const [zipArchive, setZipArchive] = useState(false);
  const [pdfPassword, setPdfPassword] = useState("");
  const [passwordField, setPasswordField] = useState("");
  const [report, setReport] = useState<MailMergeReport | null>(null);
  const [preview, setPreview] = useState<MailMergePreviewResult | null>(null);
  const [previewBusy, setPreviewBusy] = useState(false);
  const [busy, setBusy] = useState(false);
  const [templateLabel, setTemplateLabel] = useState("");
  const [dataLabel, setDataLabel] = useState("");
  const [dirLabel, setDirLabel] = useState("");

  const pickDocument = async (
    setter: (value: string) => void,
    label: (value: string) => void,
    extensions: string[],
  ) => {
    const picked = await pickDocumentToken(extensions).catch(() => null);
    if (picked) {
      setter(picked.token);
      label(picked.name);
      setPreview(null);
    }
  };

  const pickDirectory = async (setter: (value: string) => void, label: (value: string) => void) => {
    const picked = await pickDirectoryToken().catch(() => null);
    if (picked) {
      setter(picked.token);
      label(picked.name);
    }
  };

  const loadPreview = async (rowIndex = 0) => {
    if (!template || !data) {
      useToasts.getState().push({ kind: "info", title: t("mailMerge.needPreviewInputs") });
      return;
    }
    setPreviewBusy(true);
    try {
      const result = await mailMergePreview({ template, data, rowIndex });
      setPreview(result);
    } catch (error) {
      reportError(error, t);
    } finally {
      setPreviewBusy(false);
    }
  };

  const run = async () => {
    if (!template || !data || !outputDir) {
      useToasts.getState().push({ kind: "info", title: t("mailMerge.needInputs") });
      return;
    }
    setBusy(true);
    setReport(null);
    try {
      const result = await mailMerge({
        template,
        data,
        outputDir,
        format,
        nameField: nameField.trim() || undefined,
        zipArchive,
        pdfPassword: format === "pdf" && pdfPassword ? pdfPassword : undefined,
        passwordField: format === "pdf" && passwordField.trim() ? passwordField.trim() : undefined,
      });
      setReport(result);
      useToasts.getState().push({
        kind: result.errors.length ? "info" : "success",
        title: t.plural("mailMerge.done", result.produced.length, { count: result.produced.length }),
      });
    } catch (error) {
      reportError(error, t);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Screen title={t("mailMerge.title")} subtitle={t("mailMerge.subtitle")}>
      <div className="flex flex-col gap-4">
        <Card className="p-5 flex flex-col gap-3">
          <Field label={t("mailMerge.template")} hint={t("mailMerge.templateHint")}>
            <div className="flex items-center gap-2">
              <TextInput
                value={templateLabel || template}
                onChange={(event) => {
                  setTemplateLabel("");
                  setTemplate(event.target.value);
                  setPreview(null);
                }}
              />
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void pickDocument(setTemplate, setTemplateLabel, ["docx", "odt"])}
              >
                <FileText size={14} />
              </Button>
            </div>
          </Field>
          <Field label={t("mailMerge.data")} hint={t("mailMerge.dataHint")}>
            <div className="flex items-center gap-2">
              <TextInput
                value={dataLabel || data}
                onChange={(event) => {
                  setDataLabel("");
                  setData(event.target.value);
                  setPreview(null);
                }}
              />
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void pickDocument(setData, setDataLabel, ["csv", "tsv", "txt"])}
              >
                <FileSpreadsheet size={14} />
              </Button>
            </div>
          </Field>
          <Field label={t("mailMerge.outputDir")}>
            <div className="flex items-center gap-2">
              <TextInput
                value={dirLabel || outputDir}
                onChange={(event) => {
                  setDirLabel("");
                  setOutputDir(event.target.value);
                }}
              />
              <Button size="sm" variant="ghost" onClick={() => void pickDirectory(setOutputDir, setDirLabel)}>
                {t("mailMerge.choose")}
              </Button>
            </div>
          </Field>
          <Field label={t("mailMerge.format")}>
            <Segmented<"pdf" | "docx">
              value={format}
              onChange={setFormat}
              options={[
                { value: "pdf", label: "PDF" },
                { value: "docx", label: "DOCX" },
              ]}
            />
          </Field>
          <Field label={t("mailMerge.nameField")} hint={t("mailMerge.nameFieldHint")}>
            <TextInput value={nameField} onChange={(event) => setNameField(event.target.value)} />
          </Field>
          <label className="check text-sm">
            <input type="checkbox" checked={zipArchive} onChange={(e) => setZipArchive(e.target.checked)} />
            {t("mailMerge.zipArchive")}
          </label>
          {format === "pdf" ? (
            <div className="grid gap-3" style={{ gridTemplateColumns: "1fr 1fr" }}>
              <Field label={t("mailMerge.pdfPassword")} hint={t("mailMerge.pdfPasswordHint")}>
                <TextInput
                  type="password"
                  aria-label={t("mailMerge.pdfPassword")}
                  value={pdfPassword}
                  onChange={(event) => setPdfPassword(event.target.value)}
                />
              </Field>
              <Field label={t("mailMerge.passwordField")} hint={t("mailMerge.passwordFieldHint")}>
                <TextInput
                  aria-label={t("mailMerge.passwordField")}
                  value={passwordField}
                  onChange={(event) => setPasswordField(event.target.value)}
                />
              </Field>
            </div>
          ) : null}
          <div className="flex items-center gap-2 flex-wrap">
            <Button size="sm" variant="ghost" disabled={previewBusy} onClick={() => void loadPreview(0)}>
              <Eye size={14} /> {t("mailMerge.previewBtn")}
            </Button>
            <Button size="sm" variant="primary" disabled={busy} onClick={() => void run()}>
              <Play size={14} /> {t("mailMerge.run")}
            </Button>
          </div>
        </Card>

        {preview ? (
          <div data-testid="mail-merge-preview">
            <Card className="p-5 flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <strong>{t("mailMerge.previewTitle")}</strong>
                {preview.rowCount > 0 ? (
                  <div className="flex items-center gap-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-label={t("mailMerge.prevRow")}
                      disabled={previewBusy || preview.rowIndex <= 0}
                      onClick={() => void loadPreview(preview.rowIndex - 1)}
                    >
                      <ChevronLeft size={14} />
                    </Button>
                    <span className="text-xs muted tabular-nums">
                      {preview.rowIndex + 1} / {preview.rowCount}
                    </span>
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-label={t("mailMerge.nextRow")}
                      disabled={previewBusy || preview.rowIndex + 1 >= preview.rowCount}
                      onClick={() => void loadPreview(preview.rowIndex + 1)}
                    >
                      <ChevronRight size={14} />
                    </Button>
                  </div>
                ) : null}
              </div>
              {preview.placeholders.length > 0 ? (
                <div className="flex items-center gap-1 flex-wrap text-xs">
                  <span className="muted">{t("mailMerge.placeholders")}:</span>
                  {preview.placeholders.map((name) => (
                    <Badge key={name} tone={preview.missingFields.includes(name) ? "warn" : "accent"}>
                      {`{{${name}}}`}
                    </Badge>
                  ))}
                </div>
              ) : null}
              {preview.headers.length > 0 ? (
                <div className="flex items-center gap-1 flex-wrap text-xs">
                  <span className="muted">{t("mailMerge.headers")}:</span>
                  {preview.headers.map((header) => (
                    <Badge key={header}>{header}</Badge>
                  ))}
                </div>
              ) : null}
              {preview.missingFields.length > 0 ? (
                <p className="text-sm" style={{ color: "var(--danger, #dc2626)" }}>
                  {t("mailMerge.missingFieldsWarning", { fields: preview.missingFields.join(", ") })}
                </p>
              ) : null}
              <pre
                className="text-xs whitespace-pre-wrap p-3 rounded-lg"
                style={{ background: "var(--surface-2)", maxHeight: 240, overflow: "auto" }}
              >
                {preview.previewText}
              </pre>
            </Card>
          </div>
        ) : null}

        {report ? (
          <Card className="p-5 flex flex-col gap-2">
            <strong>{t("mailMerge.result")}</strong>
            <p className="text-sm">
              {t.plural("mailMerge.produced", report.produced.length, { count: report.produced.length })}
            </p>
            {report.archivePath ? (
              <p className="text-xs muted" data-testid="mail-merge-archive-path">
                {t("mailMerge.archiveCreated", { path: report.archivePath })}
              </p>
            ) : null}
            {report.errors.length ? (
              <ul className="text-sm" style={{ color: "var(--danger, #dc2626)" }}>
                {report.errors.map((error) => (
                  <li key={error.row}>
                    {t("mailMerge.row", { row: error.row })}: {error.message}
                  </li>
                ))}
              </ul>
            ) : null}
          </Card>
        ) : null}
      </div>
    </Screen>
  );
}
