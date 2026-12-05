/**
 * 运行时性能监控（默认关闭，按需开启）。
 *
 * 用途：定位「页面卡」「加载久」这类现场问题时，能在不接调试器的情况下
 * 拿到长任务、JS 堆、帧率和关键操作耗时的数据。
 *
 * 开启方式（任一）：
 * - 开发者工具控制台执行 `window.__cachepalPerf.start()`
 * - URL 带 `?perf=1`
 *
 * 设计约束：
 * - 关闭时零开销：不注册 observer、不起定时器、不采样帧率。
 * - 不默认上报：数据只留在内存环形缓冲与 console，避免采集用户隐私数据。
 */

import { FPSMonitor, MemoryMonitor } from "@/utils/performance";

export interface LongTaskSample {
  start: number;
  duration: number;
}

export interface PerfSnapshot {
  longTasks: LongTaskSample[];
  longTaskTotal: number;
  fps: { average: number; worst: number } | null;
  memory: { current: number; average: number; peak: number } | null;
  operations: Record<string, { count: number; total: number; worst: number }>;
  uptimeMs: number;
}

const LONG_TASK_LIMIT = 200;

class PerfMonitor {
  private startedAt = 0;
  private longTasks: LongTaskSample[] = [];
  private longTaskTotal = 0;
  private observer: PerformanceObserver | null = null;
  private fps = new FPSMonitor();
  private memory = new MemoryMonitor();
  private operations = new Map<string, { count: number; total: number; worst: number }>();
  private running = false;

  get active(): boolean {
    return this.running;
  }

  start(): void {
    if (this.running) return;
    this.running = true;
    this.startedAt = performance.now();
    this.fps.start();
    // memory 在非 Chromium 内核（macOS WKWebView）不受支持，内部会自行跳过。
    this.memory.start();

    if (typeof PerformanceObserver !== "undefined") {
      try {
        this.observer = new PerformanceObserver((list) => {
          for (const entry of list.getEntries()) {
            this.longTaskTotal += 1;
            this.longTasks.push({ start: entry.startTime, duration: entry.duration });
            // 只保留最近 N 条，避免长会话下无限增长。
            if (this.longTasks.length > LONG_TASK_LIMIT) this.longTasks.shift();
          }
        });
        this.observer.observe({ entryTypes: ["longtask"] });
      } catch {
        // 该内核不支持 longtask（Safari），其余指标照常采集。
        this.observer = null;
      }
    }
    console.info("[perf] 性能监控已开启，执行 window.__cachepalPerf.snapshot() 查看数据");
  }

  stop(): void {
    if (!this.running) return;
    this.running = false;
    this.observer?.disconnect();
    this.observer = null;
    this.fps.stop();
    this.memory.stop();
    console.info("[perf] 性能监控已停止");
  }

  /** 记录一次操作耗时（毫秒）。 */
  record(operation: string, durationMs: number): void {
    if (!this.running) return;
    const current = this.operations.get(operation) ?? { count: 0, total: 0, worst: 0 };
    current.count += 1;
    current.total += durationMs;
    current.worst = Math.max(current.worst, durationMs);
    this.operations.set(operation, current);
  }

  snapshot(): PerfSnapshot {
    const operations: PerfSnapshot["operations"] = {};
    for (const [key, value] of this.operations) operations[key] = value;
    return {
      longTasks: [...this.longTasks],
      longTaskTotal: this.longTaskTotal,
      fps: this.fps.stats(),
      memory: this.memory.stats(),
      operations,
      uptimeMs: this.running ? performance.now() - this.startedAt : 0,
    };
  }

  /** 打印一份可读摘要，便于让用户截图反馈。 */
  report(): void {
    const snap = this.snapshot();
    const worst = [...snap.longTasks].sort((a, b) => b.duration - a.duration).slice(0, 10);
    console.group("[perf] 性能摘要");
    console.info("采样时长(ms):", Math.round(snap.uptimeMs));
    console.info("长任务总数:", snap.longTaskTotal, "最差 10 条:", worst);
    console.info("帧率:", snap.fps);
    console.info("JS 堆(MB):", snap.memory);
    console.table(snap.operations);
    console.groupEnd();
  }

  reset(): void {
    this.longTasks = [];
    this.longTaskTotal = 0;
    this.operations.clear();
    this.fps.reset();
    this.memory.reset();
    this.startedAt = performance.now();
  }
}

export const perfMonitor = new PerfMonitor();

declare global {
  interface Window {
    __cachepalPerf?: PerfMonitor;
  }
}

/** 挂到全局，仅在需要时开启；URL 带 ?perf=1 时自动开始。 */
export function installPerfMonitor(): void {
  if (typeof window === "undefined") return;
  window.__cachepalPerf = perfMonitor;
  if (new URLSearchParams(window.location.search).has("perf")) perfMonitor.start();
}
