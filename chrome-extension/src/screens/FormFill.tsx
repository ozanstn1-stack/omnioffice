import { useEffect, useState } from "react";
import { FileCheck2 } from "lucide-react";
import { Card } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { fillPdfForm, listPdfFormFields, type PdfFormFieldInfo } from "../lib/pdf-v22";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";

export function FormFillScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [fields, setFields] = useState<PdfFormFieldInfo[]>([]);
  const [values, setValues] = useState<Record<string, string>>({});
  const [flatten, setFlatten] = useState(false);

  useEffect(() => {
    const file = session.primary;
    if (!file) {
      setFields([]);
      setValues({});
      return;
    }
    let active = true;
    void listPdfFormFields(file.bytes)
      .then((found) => {
        if (!active) return;
        setFields(found);
        setValues(Object.fromEntries(found.map((f) => [f.name, f.value])));
      })
      .catch(() => {
        if (!active) return;
        setFields([]);
        setValues({});
      });
    return () => {
      active = false;
    };
  }, [session.primary]);

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const out = await fillPdfForm(session.primary.bytes, values, flatten);
      return resultFor(
        suggestedName(session.primary.name, flatten ? "_filled_flat" : "_filled"),
        out,
        `${fields.length} field(s) updated`,
      );
    }, "Filling form");

  return (
    <Screen
      title="Form Fill & Flatten"
      subtitle="Fill AcroForm text, checkbox, dropdown, and radio fields locally."
      actions={<FileCheck2 size={18} className="muted" />}
    >
      <TwoColumn
        main={
          !session.primary ? (
            <DropArea session={session} />
          ) : (
            <>
              <OptionCard title="Document">
                <FileChips session={session} />
              </OptionCard>
              <OptionCard title="Form fields">
                {fields.length === 0 ? (
                  <p className="text-xs muted">No editable AcroForm fields were detected in this PDF.</p>
                ) : (
                  <div className="flex flex-col gap-2.5 text-xs">
                    {fields.map((field) => (
                      <label key={field.name} className="flex flex-col gap-1">
                        <span className="font-medium">{field.name}</span>
                        {field.kind === "checkbox" ? (
                          <input
                            type="checkbox"
                            checked={values[field.name] === "true"}
                            onChange={(e) => setValues((prev) => ({ ...prev, [field.name]: e.target.checked ? "true" : "false" }))}
                          />
                        ) : field.kind === "dropdown" || field.kind === "radio" ? (
                          <select
                            className="input"
                            value={values[field.name] ?? ""}
                            onChange={(e) => setValues((prev) => ({ ...prev, [field.name]: e.target.value }))}
                          >
                            <option value="">—</option>
                            {(field.options ?? []).map((opt) => (
                              <option key={opt} value={opt}>
                                {opt}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <input
                            type="text"
                            className="input"
                            value={values[field.name] ?? ""}
                            onChange={(e) => setValues((prev) => ({ ...prev, [field.name]: e.target.value }))}
                          />
                        )}
                      </label>
                    ))}
                    <label className="flex items-center gap-2 mt-2">
                      <input type="checkbox" checked={flatten} onChange={(e) => setFlatten(e.target.checked)} />
                      <span>Flatten form fields after filling</span>
                    </label>
                  </div>
                )}
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Flattening converts interactive fields into static page content so they cannot be edited later.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Save filled PDF" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
