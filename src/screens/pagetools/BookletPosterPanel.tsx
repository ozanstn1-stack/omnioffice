import { useState } from "react";
import { Field, Segmented, Slider, TextInput, Toggle } from "../../components/ui";
import { OutputBar, ResultCard } from "../../components/files";
import { OptionCard } from "../../components/layout";
import { pdfBooklet, pdfPoster, type BookletOptions, type PosterOptions } from "../../lib/api";
import { useT } from "../../lib/i18n";
import type { ToolSession } from "../../lib/useTool";

export function BookletPosterPanel({ mode, session }: { mode: "booklet" | "poster"; session: ToolSession }) {
  const t = useT();
  const [booklet, setBooklet] = useState<BookletOptions>({
    pageSize: "a4",
    rtl: false,
    marginPt: 18,
    gutterPt: 12,
    border: false,
  });
  const [poster, setPoster] = useState<PosterOptions>({
    cols: 2,
    rows: 2,
    overlapPt: 18,
    cutMarks: true,
    pageSize: "a4",
  });

  const runBooklet = () =>
    session.run(async (jobId, overwrite) =>
      pdfBooklet(
        session.primary?.path ?? "",
        session.outputSpec(overwrite),
        booklet,
        jobId,
        session.password || undefined,
      ),
    );

  const runPoster = () =>
    session.run(async (jobId, overwrite) =>
      pdfPoster(
        session.primary?.path ?? "",
        session.outputSpec(overwrite),
        poster,
        jobId,
        session.password || undefined,
      ),
    );

  if (mode === "booklet") {
    return (
      <>
        <OutputBar
          session={session}
          runLabel={t("pageTools.applyBooklet")}
          disabled={!session.primary}
          onRun={() => void runBooklet()}
        />
        <OptionCard title={t("pageTools.bookletTitle")}>
          <p className="muted small">{t("pageTools.bookletHint")}</p>
          <Field label={t("pageTools.nupPageSize")}>
            <select
              className="select"
              value={booklet.pageSize}
              onChange={(event) => setBooklet((prev) => ({ ...prev, pageSize: event.target.value }))}
            >
              <option value="a4">{t("pageTools.paperA4")}</option>
              <option value="letter">{t("pageTools.paperLetter")}</option>
              <option value="source">{t("pageTools.nupSource")}</option>
            </select>
          </Field>
          <Toggle
            checked={booklet.rtl}
            onChange={(value) => setBooklet((prev) => ({ ...prev, rtl: value }))}
            label={t("pageTools.bookletRtl")}
          />
          <Field label={t("pageTools.nupMargin")}>
            <Slider
              value={booklet.marginPt}
              min={0}
              max={72}
              onChange={(value) => setBooklet((prev) => ({ ...prev, marginPt: value }))}
            />
          </Field>
          <Field label={t("pageTools.nupGutter")}>
            <Slider
              value={booklet.gutterPt}
              min={0}
              max={48}
              onChange={(value) => setBooklet((prev) => ({ ...prev, gutterPt: value }))}
            />
          </Field>
          <Toggle
            checked={booklet.border}
            onChange={(value) => setBooklet((prev) => ({ ...prev, border: value }))}
            label={t("pageTools.nupBorder")}
          />
        </OptionCard>
        {session.result ? <ResultCard result={session.result} onReset={session.resetResult} /> : null}
      </>
    );
  }

  return (
    <>
      <OutputBar
        session={session}
        runLabel={t("pageTools.applyPoster")}
        disabled={!session.primary}
        onRun={() => void runPoster()}
      />
      <OptionCard title={t("pageTools.posterTitle")}>
        <p className="muted small">{t("pageTools.posterHint")}</p>
        <div className="row" style={{ gap: 10 }}>
          <Field label={t("pageTools.posterCols")}>
            <TextInput
              type="number"
              min={1}
              max={6}
              value={poster.cols}
              onChange={(event) =>
                setPoster((prev) => ({ ...prev, cols: Math.max(1, Math.min(6, Number(event.target.value) || 1)) }))
              }
            />
          </Field>
          <Field label={t("pageTools.posterRows")}>
            <TextInput
              type="number"
              min={1}
              max={6}
              value={poster.rows}
              onChange={(event) =>
                setPoster((prev) => ({ ...prev, rows: Math.max(1, Math.min(6, Number(event.target.value) || 1)) }))
              }
            />
          </Field>
        </div>
        <Field label={t("pageTools.nupPageSize")}>
          <Segmented<"a4" | "letter" | "source">
            value={poster.pageSize as "a4" | "letter" | "source"}
            onChange={(value) => setPoster((prev) => ({ ...prev, pageSize: value }))}
            options={[
              { value: "a4", label: t("pageTools.paperA4") },
              { value: "letter", label: t("pageTools.paperLetter") },
              { value: "source", label: t("pageTools.nupSource") },
            ]}
          />
        </Field>
        <Field label={t("pageTools.posterOverlap")}>
          <Slider
            value={poster.overlapPt}
            min={0}
            max={72}
            onChange={(value) => setPoster((prev) => ({ ...prev, overlapPt: value }))}
          />
        </Field>
        <Toggle
          checked={poster.cutMarks}
          onChange={(value) => setPoster((prev) => ({ ...prev, cutMarks: value }))}
          label={t("pageTools.posterCutMarks")}
        />
      </OptionCard>
      {session.result ? <ResultCard result={session.result} onReset={session.resetResult} /> : null}
    </>
  );
}
