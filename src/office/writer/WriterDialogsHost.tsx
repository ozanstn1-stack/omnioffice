import { lazy, Suspense, type ReactNode } from "react";
import { useT } from "../../lib/i18n";
import type {
  Block,
  CitationEntry,
  CitationStyle,
  FieldRef,
  ImageData,
  SectionProps,
  TextDocument,
} from "../../lib/office-types";
import type { AiEditResult } from "../../lib/types";
import { Dialog } from "../office-ui";
import { ImageOptions, WatermarkOptions } from "./objects";
import { WriterAiDialog, type WriterAiTask } from "./WriterAiDialog";
import { WriterChartModal, type WriterChartDialogState } from "./WriterChartBlock";
import { acceptRevision, rejectRevision, revisionList } from "./revisions";
import { upsertBibliographyBlocks } from "./citations";
import type { WordSpellError } from "./spell";
import type { LetterViolation } from "../../lib/official-letter";
import type { useAiStatus } from "../ai/editor-ai";

const FindReplaceDialog = lazy(() =>
  import("./panels/FindReplaceDialog").then((m) => ({ default: m.FindReplaceDialog })),
);
const CommentsPane = lazy(() => import("./panels/CommentsPane").then((m) => ({ default: m.CommentsPane })));
const ReviewPane = lazy(() => import("./panels/ReviewPane").then((m) => ({ default: m.ReviewPane })));
const SectionsDialog = lazy(() => import("./panels/SectionsDialog").then((m) => ({ default: m.SectionsDialog })));
const SpellPane = lazy(() => import("./panels/SpellPane").then((m) => ({ default: m.SpellPane })));
const RegulationPane = lazy(() => import("./panels/RegulationPane").then((m) => ({ default: m.RegulationPane })));
const CrossReferenceDialog = lazy(() =>
  import("./panels/CrossReferenceDialog").then((m) => ({ default: m.CrossReferenceDialog })),
);
const WriterQrDialog = lazy(() => import("./WriterQrDialog").then((m) => ({ default: m.WriterQrDialog })));
const WriterCitationDialog = lazy(() =>
  import("./panels/WriterCitationDialog").then((m) => ({ default: m.WriterCitationDialog })),
);

export interface WriterDialogsHostProps {
  document: TextDocument;
  docId: string;
  revisionAuthorName: string;
  aiStatus: ReturnType<typeof useAiStatus>;
  sections: SectionProps[];
  findOpen: boolean;
  findText: string;
  replaceText: string;
  matchCase: boolean;
  wholeWord: boolean;
  useRegex: boolean;
  search: unknown;
  findStatus: string;
  onFindText: (v: string) => void;
  onReplaceText: (v: string) => void;
  onMatchCase: (v: boolean) => void;
  onWholeWord: (v: boolean) => void;
  onUseRegex: (v: boolean) => void;
  onFindStep: (next: boolean) => void;
  onReplaceCurrent: () => void;
  onReplaceAll: () => void;
  onCloseFind: () => void;
  aiJob: { task: WriterAiTask; original: string; wholeParagraph: boolean } | null;
  onAcceptAi: (result: AiEditResult) => void;
  onCloseAi: () => void;
  insertTable: boolean;
  tableGrid: ReactNode;
  onCloseTable: () => void;
  selectedImage: number | null;
  onCloseImage: () => void;
  chartDialog: WriterChartDialogState | null;
  currentBlocks: () => Block[];
  insertBlockAfter: (index: number, block: Block) => void;
  updateBlock: (index: number, block: Block) => void;
  selectBlock: (index: number | null) => void;
  onCloseChart: () => void;
  watermarkOpen: boolean;
  onCloseWatermark: () => void;
  commentsOpen: boolean;
  onCloseComments: () => void;
  reviewOpen: boolean;
  activeRevision: string | null;
  onSelectRevision: (id: string | null) => void;
  onBumpLayout: () => void;
  onCloseReview: () => void;
  spellOpen: boolean;
  spellErrors: WordSpellError[];
  spellLoading: boolean;
  onRecheckSpell: () => void;
  onJumpToBlock: (index: number) => void;
  onApplySpell: (error: WordSpellError, suggestion: string) => void;
  onCloseSpell: () => void;
  regulationOpen: boolean;
  regulationViolations: LetterViolation[];
  onRecheckRegulation: () => void;
  onFixRegulation: (id: string) => void;
  onFixAllRegulations: () => void;
  onCloseRegulation: () => void;
  fieldOpen: boolean;
  fieldKind: FieldRef["kind"];
  onFieldKind: (k: FieldRef["kind"]) => void;
  fieldTarget: string;
  onFieldTarget: (v: string) => void;
  bookmarkName: string;
  onBookmarkName: (v: string) => void;
  onInsertField: (kind: FieldRef["kind"], target?: string) => void;
  onAddBookmark: () => void;
  onCloseField: () => void;
  sectionsOpen: boolean;
  onUpdateSection: (index: number, patch: Partial<SectionProps>) => void;
  onRemoveSectionBreak: (index: number) => void;
  onCloseSections: () => void;
  qrOpen: boolean;
  onCloseQr: () => void;
  citationsOpen: boolean;
  onCloseCitations: () => void;
  onInsertCitationField: (entry: CitationEntry, formatted: string) => void;
  update: (fn: (doc: TextDocument) => TextDocument) => void;
}

export function WriterDialogsHost(props: WriterDialogsHostProps) {
  const t = useT();
  const { document, update } = props;

  return (
    <>
      {props.findOpen ? (
        <Suspense fallback={null}>
          <FindReplaceDialog
            findText={props.findText}
            replaceText={props.replaceText}
            matchCase={props.matchCase}
            wholeWord={props.wholeWord}
            useRegex={props.useRegex}
            onFindText={props.onFindText}
            onReplaceText={props.onReplaceText}
            onMatchCase={props.onMatchCase}
            onWholeWord={props.onWholeWord}
            onUseRegex={props.onUseRegex}
            search={props.search as never}
            status={props.findStatus}
            onStep={props.onFindStep}
            onReplace={props.onReplaceCurrent}
            onReplaceAll={props.onReplaceAll}
            onClose={props.onCloseFind}
          />
        </Suspense>
      ) : null}

      {props.aiJob ? (
        <WriterAiDialog
          task={props.aiJob.task}
          docId={props.docId}
          status={props.aiStatus}
          original={props.aiJob.original}
          wholeParagraph={props.aiJob.wholeParagraph}
          onAccept={props.onAcceptAi}
          onClose={props.onCloseAi}
        />
      ) : null}

      {props.insertTable ? (
        <Dialog title={t("writer.insertTable")} onClose={props.onCloseTable}>
          {props.tableGrid}
        </Dialog>
      ) : null}

      {props.selectedImage !== null && document.blocks[props.selectedImage]?.type === "image" ? (
        <Dialog title={t("writer.imageOptions")} onClose={props.onCloseImage}>
          <ImageOptions
            block={document.blocks[props.selectedImage] as Extract<Block, { type: "image" }>}
            onChange={(width, height, align, caption, wrap) =>
              update((doc) => {
                const blocks = [...doc.blocks];
                const block = blocks[props.selectedImage!];
                if (block?.type === "image")
                  blocks[props.selectedImage!] = { ...block, widthPt: width, heightPt: height, align, caption, wrap };
                return { ...doc, blocks };
              })
            }
          />
        </Dialog>
      ) : null}

      <WriterChartModal
        dialog={props.chartDialog}
        currentBlocks={props.currentBlocks}
        insertBlockAfter={props.insertBlockAfter}
        updateBlock={props.updateBlock}
        selectBlock={props.selectBlock}
        onClose={props.onCloseChart}
      />

      {props.watermarkOpen ? (
        <Dialog title={t("writer.watermark")} onClose={props.onCloseWatermark}>
          <WatermarkOptions
            watermark={document.watermark ?? null}
            onApply={(watermark) => {
              update((doc) => ({ ...doc, watermark }));
              props.onCloseWatermark();
            }}
            onRemove={() => {
              update((doc) => ({ ...doc, watermark: null }));
              props.onCloseWatermark();
            }}
          />
        </Dialog>
      ) : null}

      {props.commentsOpen ? (
        <Suspense fallback={null}>
          <CommentsPane
            document={document}
            author={props.revisionAuthorName}
            update={update}
            onClose={props.onCloseComments}
          />
        </Suspense>
      ) : null}

      {props.reviewOpen ? (
        <Suspense fallback={null}>
          <ReviewPane
            revisions={revisionList(document)}
            active={props.activeRevision}
            onSelect={props.onSelectRevision}
            onResolve={(id, accept) => {
              update((doc) => (accept ? acceptRevision : rejectRevision)(doc, id));
              props.onSelectRevision(null);
              props.onBumpLayout();
            }}
            onClose={props.onCloseReview}
          />
        </Suspense>
      ) : null}

      {props.spellOpen ? (
        <Suspense fallback={null}>
          <SpellPane
            errors={props.spellErrors}
            loading={props.spellLoading}
            onRecheck={props.onRecheckSpell}
            onJump={props.onJumpToBlock}
            onApply={props.onApplySpell}
            onClose={props.onCloseSpell}
          />
        </Suspense>
      ) : null}

      {props.regulationOpen ? (
        <Suspense fallback={null}>
          <RegulationPane
            violations={props.regulationViolations}
            onRecheck={props.onRecheckRegulation}
            onJump={props.onJumpToBlock}
            onFix={props.onFixRegulation}
            onFixAll={props.onFixAllRegulations}
            onClose={props.onCloseRegulation}
          />
        </Suspense>
      ) : null}

      {props.fieldOpen ? (
        <Suspense fallback={null}>
          <CrossReferenceDialog
            kind={props.fieldKind}
            onKind={props.onFieldKind}
            target={props.fieldTarget}
            onTarget={props.onFieldTarget}
            bookmarks={document.bookmarks ?? []}
            bookmarkName={props.bookmarkName}
            onBookmarkName={props.onBookmarkName}
            onInsert={props.onInsertField}
            onAddBookmark={props.onAddBookmark}
            onClose={props.onCloseField}
          />
        </Suspense>
      ) : null}

      {props.sectionsOpen ? (
        <Suspense fallback={null}>
          <SectionsDialog
            sections={props.sections}
            onUpdate={props.onUpdateSection}
            onRemoveBreak={props.onRemoveSectionBreak}
            onClose={props.onCloseSections}
          />
        </Suspense>
      ) : null}

      {props.qrOpen ? (
        <Suspense fallback={null}>
          <WriterQrDialog
            onInsert={(pngBase64, payload, sizePt) => {
              const image: ImageData = { name: "qr-code.png", mime: "image/png", dataBase64: pngBase64, alt: payload };
              const active = window.document.activeElement as HTMLElement | null;
              const index = active?.dataset?.blockIndex
                ? Number(active.dataset.blockIndex) + 1
                : props.currentBlocks().length;
              props.insertBlockAfter(index - 1, {
                type: "image",
                image,
                widthPt: sizePt,
                heightPt: sizePt,
                align: "center",
                caption: payload,
                wrap: "inline",
              });
            }}
            onClose={props.onCloseQr}
          />
        </Suspense>
      ) : null}

      {props.citationsOpen ? (
        <Suspense fallback={null}>
          <WriterCitationDialog
            citations={document.citations ?? []}
            style={(document.citationStyle ?? "apa") as CitationStyle}
            onChangeStyle={(citationStyle) => update((doc) => ({ ...doc, citationStyle }))}
            onChangeCitations={(citations) => update((doc) => ({ ...doc, citations }))}
            onInsertCitation={props.onInsertCitationField}
            onUpdateBibliography={() =>
              update((doc) => ({
                ...doc,
                blocks: upsertBibliographyBlocks(
                  doc.blocks,
                  doc.citations ?? [],
                  (doc.citationStyle ?? "apa") as CitationStyle,
                  t("writer.citationHeading"),
                ),
              }))
            }
            onClose={props.onCloseCitations}
          />
        </Suspense>
      ) : null}
    </>
  );
}
