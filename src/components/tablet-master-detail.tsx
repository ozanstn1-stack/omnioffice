import type { ReactNode } from "react";
import { useTabletLayout } from "../lib/viewport";

/**
 * Responsive master-detail layout for tablet viewports (>= 768px / tablet hook):
 * renders a sticky side master list (`minmax(280px, 340px)`) next to the detail
 * panel, and stacks cleanly on phone viewports.
 */
export function TabletMasterDetail({
  master,
  detail,
  active = true,
  className = "",
}: {
  master: ReactNode;
  detail: ReactNode;
  active?: boolean;
  className?: string;
}) {
  const tablet = useTabletLayout();
  if (!tablet || !active) {
    return (
      <div className={`flex flex-col gap-4 ${className}`.trim()}>
        {master}
        {detail}
      </div>
    );
  }
  return (
    <div
      data-layout="tablet-master-detail"
      className={`grid gap-4 items-start ${className}`.trim()}
      style={{ gridTemplateColumns: "minmax(280px, 340px) minmax(0, 1fr)" }}
    >
      <div className="flex flex-col gap-2" style={{ position: "sticky", top: 12 }}>
        {master}
      </div>
      <div className="flex flex-col gap-3 min-w-0">{detail}</div>
    </div>
  );
}
