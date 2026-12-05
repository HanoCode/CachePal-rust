import { Channel, invoke } from "@tauri-apps/api/core";

/** 前端只传角色与文本；系统提示由调用方显式构造，后端不做隐式拼接。 */
export interface AiChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface AiDelta {
  kind: "text" | "reasoning" | "status";
  text: string;
}

export interface AssistantFacts {
  domain: string;
  items: Array<Record<string, unknown>>;
  metrics?: Record<string, unknown>;
}

const ASSISTANT_SYSTEM = `你是 CachePal 的 AI 助手。工作边界：
- 只依据下方「扫描事实」与用户问题回答，不编造文件路径、命令、体积或风险等级。
- 当用户询问当前系统、缓存、磁盘、大文件、内存等需要真实数据的问题时，必须先调用 scan_system_facts 工具；若下方事实为空也必须先调用该工具，等待返回后再分析。
- 工具返回后只依据返回事实回答；工具失败或无数据时如实说明，不要编造。
- 不输出可执行命令；建议只陈述可自行检查的方向，不替用户执行清理、删除或修改系统设置。
- 用用户提问所用的语言，简洁、分段作答。`;

export const EXPLAIN_SYSTEM = `你是 CachePal 的扫描结果解读助手。只依据给定元数据解读，严禁输出文件路径、文件内容或可执行命令。
严格按四段输出，每段不超过三句：
概述：这项扫描结果是什么。
用途：它通常由什么产生、作用是什么。
影响：保留/处理它可能带来的影响；不确定就说明不确定。
建议：仅给出可自行检查的注意事项，不给删除指令。`;

/** 真流式聊天：delta 来自模型，不是本地按字符切片。 */
export async function streamAiChat(
  messages: AiChatMessage[],
  onDelta: (delta: AiDelta) => void,
  signal?: AbortSignal,
): Promise<string> {
  if (signal?.aborted) throw new Error("已取消");
  const id = await invoke<string>("ai_begin");
  const channel = new Channel<AiDelta>();
  channel.onmessage = (delta) => {
    if (!signal?.aborted) onDelta(delta);
  };
  let cancelled = () => false;
  if (signal) {
    cancelled = () => signal.aborted;
    signal.addEventListener(
      "abort",
      () => void invoke("ai_cancel", { id }).catch(() => undefined),
      { once: true },
    );
  }
  try {
    const response = await invoke<{ text: string; model: string }>("ai_chat_stream", {
      id,
      request: { messages },
      onDelta: channel,
    });
    if (cancelled()) throw new Error("已取消");
    return response.text;
  } finally {
    if (cancelled()) void invoke("ai_cancel", { id }).catch(() => undefined);
  }
}

/** 最近一次扫描的脱敏事实；后端白名单保证不含路径/命令/文件内容。 */
export async function fetchAssistantFacts(): Promise<AssistantFacts> {
  return invoke<AssistantFacts>("ai_assistant_facts");
}

export function factsAsJson(facts: AssistantFacts | null): string {
  if (!facts || facts.items.length === 0) return "扫描事实：暂无扫描结果。";
  return `扫描事实（${facts.items.length} 条，均为脱敏元数据）：\n${JSON.stringify(
    facts.items,
    null,
    2,
  )}`;
}

export function assistantMessages(
  facts: AssistantFacts | null,
  history: AiChatMessage[],
  question: string,
): AiChatMessage[] {
  return [
    { role: "system", content: `${ASSISTANT_SYSTEM}\n\n${factsAsJson(facts)}` },
    ...history.slice(-8),
    { role: "user", content: question },
  ];
}

const SAFE_FACT_KEYS = new Set([
  "id", "ruleId", "name", "label", "category", "vendor", "kind", "risk",
  "sizeBytes", "bytes", "size", "sizeMB", "itemCount", "fileCount",
  "impact", "note", "selectable", "canToggle", "canUninstall", "running",
  "protected", "isDir", "modifiedAt", "modified", "status", "count",
]);

/** 递归提取白名单字段，供「AI 解读」使用；paths/command/内容永不进入 prompt。 */
export function sanitizeFacts(input: unknown, limit = 20): Array<Record<string, unknown>> {
  const out: Array<Record<string, unknown>> = [];
  const walk = (value: unknown) => {
    if (out.length >= limit) return;
    if (Array.isArray(value)) {
      value.forEach(walk);
      return;
    }
    if (!value || typeof value !== "object") return;
    const obj = value as Record<string, unknown>;
    const safe: Record<string, unknown> = {};
    for (const key of SAFE_FACT_KEYS) {
      if (key in obj && typeof obj[key] !== "object") safe[key] = obj[key];
    }
    if (Object.keys(safe).length > 0) out.push(safe);
    for (const key of ["items", "entries", "apps", "sources", "groups", "processes", "projects"]) {
      if (key in obj) walk(obj[key]);
    }
  };
  walk(input);
  return out;
}

export function explainMessages(subject: Record<string, unknown>): AiChatMessage[] {
  return [
    { role: "system", content: EXPLAIN_SYSTEM },
    { role: "user", content: JSON.stringify(subject, null, 2) },
  ];
}
