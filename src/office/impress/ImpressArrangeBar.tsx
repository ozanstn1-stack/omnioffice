import {
  AlignCenterHorizontal,
  AlignCenterVertical,
  AlignEndHorizontal,
  AlignEndVertical,
  AlignHorizontalDistributeCenter,
  AlignStartHorizontal,
  AlignStartVertical,
  AlignVerticalDistributeCenter,
} from "lucide-react";
import { useT } from "../../lib/i18n";
import { RibbonGroup, ToolButton } from "../office-ui";

export type AlignMode = "left" | "center" | "right" | "top" | "middle" | "bottom";
export type DistributeAxis = "x" | "y";

export function ImpressArrangeBar({
  selectedCount,
  onAlign,
  onDistribute,
}: {
  selectedCount: number;
  onAlign: (mode: AlignMode) => void;
  onDistribute: (axis: DistributeAxis) => void;
}) {
  const t = useT();
  const canAlign = selectedCount >= 1;
  const canDistribute = selectedCount >= 3;
  return (
    <RibbonGroup label={t("impress.arrange")}>
      <ToolButton
        icon={<AlignStartVertical size={15} />}
        title={t("impress.alignLeft")}
        disabled={!canAlign}
        onClick={() => onAlign("left")}
      />
      <ToolButton
        icon={<AlignCenterVertical size={15} />}
        title={t("impress.alignCenter")}
        disabled={!canAlign}
        onClick={() => onAlign("center")}
      />
      <ToolButton
        icon={<AlignEndVertical size={15} />}
        title={t("impress.alignRight")}
        disabled={!canAlign}
        onClick={() => onAlign("right")}
      />
      <ToolButton
        icon={<AlignStartHorizontal size={15} />}
        title={t("impress.alignTop")}
        disabled={!canAlign}
        onClick={() => onAlign("top")}
      />
      <ToolButton
        icon={<AlignCenterHorizontal size={15} />}
        title={t("impress.alignMiddle")}
        disabled={!canAlign}
        onClick={() => onAlign("middle")}
      />
      <ToolButton
        icon={<AlignEndHorizontal size={15} />}
        title={t("impress.alignBottom")}
        disabled={!canAlign}
        onClick={() => onAlign("bottom")}
      />
      <ToolButton
        icon={<AlignHorizontalDistributeCenter size={15} />}
        title={t("impress.distributeHoriz")}
        disabled={!canDistribute}
        onClick={() => onDistribute("x")}
      />
      <ToolButton
        icon={<AlignVerticalDistributeCenter size={15} />}
        title={t("impress.distributeVert")}
        disabled={!canDistribute}
        onClick={() => onDistribute("y")}
      />
    </RibbonGroup>
  );
}
