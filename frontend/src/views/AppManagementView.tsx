import { useState } from "react";
import { ShieldAlert, Trash2 } from "lucide-react";
import { toolTabClass } from "@/components/ToolPageShell";
import { useAppUpdates } from "@/hooks/useAppUpdates";
import { useT } from "@/lib/i18n";
import { ResiduesView } from "@/views/ResiduesView";
import { UninstallView } from "@/views/UninstallView";

type Tab = "uninstall" | "residues";

/** 应用管理：卸载 / 残留两个页签；更新检查在容器内后台常驻订阅。 */
export function AppManagementView() {
  const [tab, setTab] = useState<Tab>("uninstall");
  const t = useT();
  const { updates, rescan } = useAppUpdates();

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-1 border-b border-border bg-surface px-6 py-2.5">
        <button type="button" onClick={() => setTab("uninstall")} className={toolTabClass(tab === "uninstall")}>
          <Trash2 size={14} className="mr-1.5 inline" />{t("卸载")}
        </button>
        <button type="button" onClick={() => setTab("residues")} className={toolTabClass(tab === "residues")}>
          <ShieldAlert size={14} className="mr-1.5 inline" />{t("残留")}
        </button>
      </div>
      {tab === "uninstall" ? <UninstallView updates={updates} onRescanUpdates={rescan} /> : <ResiduesView />}
    </div>
  );
}
