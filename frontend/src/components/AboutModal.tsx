import { useEffect, useRef, useState, type ReactNode } from "react";
import { t, useT } from "@/lib/i18n";
import { Bug, Check, Coffee, Mail, UserRound } from "lucide-react";
import { BrandMark } from "@/components/BrandMark";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { siteInfo, type InfoIcon } from "@/lib/siteInfo";
import { openExternal } from "@/lib/links";
import { copyText } from "@/lib/clipboard";
import { useUpdateStore } from "@/stores/updateStore";
import { showToast } from "@/stores/toastStore";
import { GitHubIcon, QQIcon, WeChatIcon } from "@/components/icons/SocialIcons";
import { Hint } from "@/components/Hint";

/** size?: number 兼容 lucide 与 SocialIcons 两类图标组件（调用签名避免 lucide propTypes 冲突）。 */
type IconComponent = (props: { size?: number; className?: string }) => ReactNode;
const ICONS: Record<InfoIcon, IconComponent> = {
  user: UserRound,
  repo: GitHubIcon,
  qq: QQIcon,
  wechat: WeChatIcon,
  coffee: Coffee,
  feedback: Bug,
};

/** 程序信息弹窗：品牌 + 版本 + 六个信息入口 + 检查更新。 */
export function AboutModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const tFn = useT();
  const version = useUpdateStore((s) => s.status?.current) || "…";
  const openUpdate = useUpdateStore((s) => s.openDialog);
  const [popover, setPopover] = useState<InfoIcon | null>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const qrEntry = siteInfo.entries.find((e) => e.icon === popover && e.qr);

  // 点击卡片外部或按 Esc 关闭浮层；Esc 时不动弹窗本身。
  useEffect(() => {
    if (!popover) return;
    const onPointerDown = (e: PointerEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(e.target as Node)) setPopover(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPopover(null);
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [popover]);

  /** GitHub Issues：跳到 /issues/new 并预填标题与正文模板。 */
  const openIssues = () => {
    const base = siteInfo.community.issuesUrl.replace(/\/$/, "");
    const title = t("CachePal 问题反馈");
    const body = [
      t("问题描述"),
      "",
      t("复现步骤"),
      "1. ",
      "",
      t("期望行为"),
      "",
      "---",
      `CachePal ${version} · ${navigator.userAgent}`,
    ].join("\n");
    void openExternal(`${base}/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`);
    setPopover(null);
  };

  const openEmail = () => {
    void openExternal(`mailto:${siteInfo.community.email}`);
    setPopover(null);
  };

  /** QQ 群：展示二维码的同时复制群号并轻提示。 */
  const copyGroupNo = async (no: string) => {
    const ok = await copyText(no);
    if (ok) showToast(t("群号复制成功"));
    // 剪贴板不可用：二维码仍展示，不打断流程。
  };

  return (
    <Modal open={open} onClose={onClose} label={t("关于 CachePal")} width={480}>
      <div className="flex flex-col items-center text-center">
        <BrandMark variant="breathe" size={72} title={t("CachePal 吉祥物")} />
        <h2 className="mt-4 text-xl font-semibold">{siteInfo.name}</h2>
        <p className="mt-1 text-sm text-text-secondary">{tFn(siteInfo.tagline)}</p>
        <div className="mt-3 flex items-center gap-2 text-xs">
          <span className="rounded-full bg-surface-2 px-2.5 py-1 text-text-secondary">{version}</span>
          <button
            type="button"
            onClick={() => {
              onClose();
              openUpdate();
            }}
            className="focus-ring interactive rounded-md px-1 py-1 text-accent hover:underline"
          >
            {t("检查更新")}
          </button>
        </div>
      </div>

      <div className="relative mt-6 grid grid-cols-3 gap-2.5">
        {siteInfo.entries.map((entry) => {
          const Icon = ICONS[entry.icon];
          const hasPopover = Boolean(entry.qr) || entry.icon === "coffee" || entry.icon === "feedback";
          const enabled = hasPopover || Boolean(entry.url);
          const isOpen = popover === entry.icon;
          return (
            <Hint content={tFn(entry.desc)}><button
              key={entry.label}
              type="button"
              disabled={!enabled}
              aria-expanded={hasPopover ? isOpen : undefined}
              onClick={() => {
                if (hasPopover) {
                  setPopover(isOpen ? null : entry.icon);
                  if (entry.qr && entry.copy && !isOpen) void copyGroupNo(entry.copy);
                } else if (entry.url) {
                  void openExternal(entry.url);
                }
              }}
              className={`icon-tilt focus-ring interactive flex flex-col items-center gap-1.5 rounded-lg border px-2 py-3 text-center disabled:cursor-default disabled:opacity-60 disabled:hover:border-border disabled:hover:bg-transparent ${
                isOpen
                  ? "border-accent/60 bg-accent-soft"
                  : "border-border hover:border-accent/40 hover:bg-surface-2"
              }`}
            >
              <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-accent-soft text-accent">
                <Icon size={16} />
              </span>
              <span className="text-xs font-medium">{tFn(entry.label)}</span>
              <span className="w-full truncate text-2xs text-text-muted">{tFn(entry.desc)}</span>
            </button></Hint>
          );
        })}

        {/* 反馈方式选择：毛玻璃浮层，两个操作项，与截图一致。 */}
        {popover === "feedback" && (
          <div
            ref={popoverRef}
            role="menu"
            className="dialog-surface glass-panel absolute right-0 top-0 z-10 w-[240px] rounded-xl p-1.5 shadow-[var(--shadow-pop)]"
          >
            <div className="border-b border-border px-2.5 py-1.5 text-xs font-semibold">
              {t("选择反馈方式")}
            </div>
            <button
              type="button"
              role="menuitem"
              onClick={openIssues}
              className="focus-ring icon-tilt flex w-full items-center gap-2.5 rounded-lg px-2 py-2 text-left hover:bg-surface-2"
            >
              <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
                <GitHubIcon size={14} />
              </span>
              <span className="min-w-0">
                <span className="block text-xs font-medium">{t("GitHub Issues")}</span>
                <span className="block truncate text-2xs text-text-muted">
                  {t("在 GitHub 上提交反馈")}
                </span>
              </span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={openEmail}
              className="focus-ring icon-tilt flex w-full items-center gap-2.5 rounded-lg px-2 py-2 text-left hover:bg-surface-2"
            >
              <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
                <Mail size={14} />
              </span>
              <span className="min-w-0">
                <span className="block text-xs font-medium">{t("发送邮件")}</span>
                <span className="block truncate text-2xs text-text-muted">
                  {t("给作者发送意见反馈邮件")}
                </span>
              </span>
            </button>
          </div>
        )}

        {/* 请我咖啡：悬浮提示，展示支付宝 / 微信支付收款码。 */}
        {popover === "coffee" && (
          <div
            ref={popoverRef}
            role="tooltip"
            className="dialog-surface glass-panel absolute left-1/2 top-0 z-10 w-[280px] -translate-x-1/2 rounded-xl p-3 shadow-[var(--shadow-pop)]"
          >
            <div className="mb-2 text-center text-xs font-medium text-text-secondary">
              {t("扫描二维码支持项目")}
            </div>
            <div className="grid grid-cols-2 gap-2">
              {(
                [
                  { label: "支付宝", src: "/qr/alipay.png" },
                  { label: "微信支付", src: "/qr/wechat-pay.png" },
                ] as const
              ).map(({ label, src }) => (
                <div key={label} className="flex flex-col items-center gap-1.5">
                  <img
                    src={src}
                    alt={t(label)}
                    className="block aspect-square w-full rounded-lg bg-white object-contain p-0.5"
                  />
                  <span className="text-2xs text-text-secondary">{t(label)}</span>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* 公众号 / QQ 群：点击卡片弹出对应二维码；QQ 群同时复制群号。 */}
        {qrEntry && (
          <div
            ref={popoverRef}
            role="tooltip"
            className="glass-panel absolute left-1/2 top-0 z-10 w-[240px] -translate-x-1/2 rounded-xl p-3 shadow-[var(--shadow-pop)]"
          >
            <div className="mb-2 text-center text-xs font-medium text-text-secondary">
              {t(popover === "qq" ? "QQ 群二维码" : "公众号二维码")}
            </div>
            <img
              src={qrEntry.qr}
              alt={t(popover === "qq" ? "QQ 群二维码" : "公众号二维码")}
              className={`mx-auto block aspect-square w-full rounded-lg object-contain p-0.5 ${popover === "qq" ? "bg-[#28272c]" : "bg-white"}`}
            />
            {qrEntry.copy && (
              <div className="mt-2 text-center text-2xs text-text-muted">
                {t("QQ 群号")} · <span className="tabular font-medium text-text-secondary">{qrEntry.copy}</span>
              </div>
            )}
          </div>
        )}
      </div>

      <div className="mt-6 flex justify-center">
        <Button variant="primary" icon={Check} onClick={onClose}>
          {t("确认")}
        </Button>
      </div>
      <p className="mt-4 text-center text-2xs text-text-muted">{siteInfo.copyright}</p>
    </Modal>
  );
}
