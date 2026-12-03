import { useT } from "@/lib/i18n";
import {
  ScanSearch,
  Palette,
  ShieldCheck,
  Undo2,
  Settings2,
  type LucideIcon,
} from "lucide-react";
import { Modal } from "@/components/Modal";

/** 指南章节：图标 + 标题 + 一段说明，内容取自 docs/user-guide.md 的真实语义。 */
function GuideSection({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children: string }) {
  return (
    <div className="card flex gap-3 p-4">
      <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
        <Icon size={16} />
      </div>
      <div className="min-w-0 leading-relaxed">
        <div className="text-sm font-semibold text-text">{title}</div>
        <p className="mt-1 text-sm text-text-secondary">{children}</p>
      </div>
    </div>
  );
}

/** 操作指南弹窗：顶部渐变头部 + 可滚动章节列表，帮助新用户理解扫描到清理的完整流程。 */
export function GuideModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const t = useT();
  return (
    <Modal open={open} onClose={onClose} label={t("操作指南")} width={560}>
      {/* 头部：柔和的强调色渐变，快速路径一句话说清最短使用路径。 */}
      <div className="-mt-2 mb-4 rounded-xl bg-gradient-to-br from-accent-soft to-transparent p-4">
        <div className="text-2xs font-medium uppercase tracking-wide text-text-muted">{t("操作指南")}</div>
        <h2 className="mt-1 text-lg font-semibold text-text">{t("快速上手 CachePal")}</h2>
        <p className="mt-1.5 text-sm leading-relaxed text-text-secondary">
          {t("最短路径：开始扫描 → 在扫描结果中勾选 → 确认清理 → 不满意可一键撤销。")}
        </p>
      </div>

      <div className="flex flex-col gap-2.5">
        <GuideSection icon={ScanSearch} title={t("基本流程")}>
          {t(
            "首页点击「开始扫描」，几秒钟扫出可再生缓存；在扫描结果中按来源勾选子项，点击清理并在确认清单中核对总大小与文件数。"
          )}
        </GuideSection>
        <GuideSection icon={Palette} title={t("颜色的含义")}>
          {t(
            "绿色为可再生项，已默认勾选；琥珀色需重新下载或代价较高，默认不勾选；红色可能无法恢复，请逐项确认。颜色只表示风险，不代表错误。"
          )}
        </GuideSection>
        <GuideSection icon={ShieldCheck} title={t("不会被清理的内容")}>
          {t(
            "配置、凭证与密钥始终锁定；会话历史默认不勾选，近 24 小时内修改过的会话受保护；模型权重只测量大小；agent 正在运行时会拒绝清理它的缓存。"
          )}
        </GuideSection>
        <GuideSection icon={Undo2} title={t("撤销与安全")}>
          {t(
            "所有删除先进系统废纸篓，不直接抹掉文件；清理完成后顶部出现「撤销」按钮，可一键还原刚才的清理。"
          )}
        </GuideSection>
        <GuideSection icon={Settings2} title={t("偏好设置")}>
          {t(
            "可设置保留最近使用项、默认删除方式（回收站或永久删除）与自动检查更新；自定义规则在侧栏「规则商店」查看。"
          )}
        </GuideSection>
      </div>
    </Modal>
  );
}
