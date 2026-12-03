import { OFFICIAL_SITE_URL } from "@/lib/links";

/**
 * 关于 / 社群弹窗的数据源。
 * 已知项（名称、副标题、官网、版权）填真实值；其余标「待补充」，等 CachePal
 * 真实资料到位后只改这里，无需动组件。url 为空时入口禁用，不打开空链接。
 */
export type InfoIcon = "user" | "repo" | "qq" | "wechat" | "coffee" | "feedback";

export interface InfoEntry {
  icon: InfoIcon;
  /** 中文原文，交给 t() 翻译。 */
  label: string;
  desc: string;
  /** 外链：点击后用系统默认浏览器打开。 */
  url?: string;
  /** 二维码资源：点击后弹出二维码浮层（公众号 / QQ 群）。 */
  qr?: string;
  /** 弹出二维码时自动复制到剪贴板的文本（QQ 群号）。 */
  copy?: string;
}

export const siteInfo = {
  name: "CachePal",
  tagline: "AI 缓存管家",
  website: OFFICIAL_SITE_URL,
  copyright: "Copyright © 2024-2026 CachePal",

  /** 关于弹窗 6 宫格。user / repo 走外链，qq / wechat 弹二维码浮层，coffee / feedback 弹浮层。 */
  entries: [
    { icon: "user", label: "作者", desc: "Ahao", url: "https://ecod.cc" },
    { icon: "repo", label: "开源仓库", desc: "HanoCode/CachePal", url: "https://github.com/HanoCode/CachePal" },
    { icon: "qq", label: "QQ 群", desc: "扫码加入 QQ 群", qr: "/qr/qq-group.png", copy: "1138514000" },
    { icon: "wechat", label: "公众号", desc: "扫码关注公众号", qr: "/qr/wechat-official.png" },
    { icon: "coffee", label: "请我咖啡", desc: "支持项目持续开发" },
    { icon: "feedback", label: "意见反馈", desc: "报告问题或提建议" },
  ] satisfies InfoEntry[],

  /** 社群弹窗 + 反馈入口。issuesUrl 为列表页，实际跳转时附加预填 query 打开 new 页。 */
  community: {
    qqGroupNo: "1138514000",
    qqGroupQr: "/qr/qq-group.png",
    /** 公众号只有二维码、无可复制的账号；留空时社群弹窗显示扫码提示。 */
    wechatAccount: "",
    wechatQr: "/qr/wechat-official.png",
    issuesUrl: "https://github.com/HanoCode/CachePal/issues",
    email: "penshell@163.com",
  },
} as const;
