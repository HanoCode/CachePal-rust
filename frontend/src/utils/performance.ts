/**
 * 前端性能工具集（纯浏览器环境，无 Node 类型依赖）。
 *
 * 只保留组件实际会用到的部分：
 * - debounce / throttle / throttleAnimationFrame：高频事件降频
 * - useDebouncedValue：搜索框去抖
 * - measureSync / measureAsync：打点耗时
 * - MemoryMonitor / FPSMonitor：运行期指标采样
 */

type Timer = ReturnType<typeof setTimeout>;

/** 尾调用防抖：持续触发只在最后一次之后执行。 */
export function debounce<A extends unknown[]>(fn: (...args: A) => void, wait = 120): ((...args: A) => void) & { cancel: () => void } {
  let timer: Timer | null = null;
  const wrapped = (...args: A) => {
    if (timer !== null) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      fn(...args);
    }, wait);
  };
  wrapped.cancel = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
  };
  return wrapped;
}

/** 首调用节流：窗口期内只执行第一次与最后一次。 */
export function throttle<A extends unknown[]>(fn: (...args: A) => void, limit = 100): (...args: A) => void {
  let last = 0;
  let timer: Timer | null = null;
  let pending: A | null = null;
  return (...args: A) => {
    const now = Date.now();
    const remaining = limit - (now - last);
    if (remaining <= 0) {
      last = now;
      fn(...args);
      return;
    }
    pending = args;
    if (timer !== null) return;
    timer = setTimeout(() => {
      timer = null;
      last = Date.now();
      if (pending) {
        const next = pending;
        pending = null;
        fn(...next);
      }
    }, remaining);
  };
}

/** 按动画帧节流：滚动/尺寸变化场景优于固定时间片。 */
export function throttleAnimationFrame<A extends unknown[]>(fn: (...args: A) => void): (...args: A) => void {
  let scheduled = false;
  let pending: A | null = null;
  return (...args: A) => {
    pending = args;
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      if (pending) {
        const next = pending;
        pending = null;
        fn(...next);
      }
    });
  };
}

/** 同步任务打点，返回 [结果, 耗时毫秒]。 */
export function measureSync<T>(label: string, fn: () => T): [T, number] {
  const start = performance.now();
  const value = fn();
  const cost = performance.now() - start;
  if (cost > 16) console.debug(`[perf] ${label} 同步耗时 ${cost.toFixed(1)}ms`);
  return [value, cost];
}

/** 异步任务打点，返回 [结果, 耗时毫秒]。 */
export async function measureAsync<T>(label: string, fn: () => Promise<T>): Promise<[T, number]> {
  const start = performance.now();
  const value = await fn();
  const cost = performance.now() - start;
  if (cost > 200) console.debug(`[perf] ${label} 异步耗时 ${cost.toFixed(0)}ms`);
  return [value, cost];
}

/** 让出主线程，用于拆分长任务，避免阻塞输入与动画。 */
export function yieldToMain(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

/** 固定容量环形采样器：只保留最近 N 个样本，避免自增长泄漏。 */
export class RingSamples {
  private readonly values: number[] = [];
  constructor(private readonly capacity = 120) {}

  push(value: number): void {
    this.values.push(value);
    if (this.values.length > this.capacity) this.values.shift();
  }

  get latest(): number | null {
    return this.values.length ? this.values[this.values.length - 1] : null;
  }

  get average(): number | null {
    if (!this.values.length) return null;
    return this.values.reduce((a, b) => a + b, 0) / this.values.length;
  }

  get max(): number | null {
    return this.values.length ? Math.max(...this.values) : null;
  }

  get min(): number | null {
    return this.values.length ? Math.min(...this.values) : null;
  }

  reset(): void {
    this.values.length = 0;
  }
}

/** Chromium 专有的 performance.memory（WebKit 下不存在，故做特性探测）。 */
interface MemoryPerformance extends Performance {
  memory?: { usedJSHeapSize: number; jsHeapSizeLimit: number };
}

/** Js 堆内存采样器；非 Chromium 环境返回 null，不伪装数据。 */
export class MemoryMonitor {
  private readonly samples: RingSamples;
  private timer: Timer | null = null;

  constructor(capacity = 120) {
    this.samples = new RingSamples(capacity);
  }

  static supported(): boolean {
    return (performance as MemoryPerformance).memory !== undefined;
  }

  start(intervalMs = 5000): void {
    this.stop();
    if (!MemoryMonitor.supported()) return;
    this.sample();
    this.timer = setInterval(() => this.sample(), intervalMs);
  }

  stop(): void {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
  }

  reset(): void {
    this.samples.reset();
  }

  private sample(): void {
    const memory = (performance as MemoryPerformance).memory;
    if (memory) this.samples.push(memory.usedJSHeapSize / 1024 / 1024);
  }

  /** 当前/平均/峰值（MB）。 */
  stats(): { current: number; average: number; peak: number } | null {
    const current = this.samples.latest;
    const average = this.samples.average;
    const peak = this.samples.max;
    if (current === null || average === null || peak === null) return null;
    return { current, average, peak };
  }
}

/** 帧率采样器：统计平均与低帧占比，用于判断滚动是否卡顿。 */
export class FPSMonitor {
  private readonly samples = new RingSamples(120);
  private raf = 0;
  private frames = 0;
  private windowStart = 0;

  start(): void {
    this.stop();
    this.windowStart = performance.now();
    this.frames = 0;
    const tick = () => {
      const now = performance.now();
      this.frames += 1;
      if (now - this.windowStart >= 1000) {
        this.samples.push((this.frames * 1000) / (now - this.windowStart));
        this.frames = 0;
        this.windowStart = now;
      }
      this.raf = requestAnimationFrame(tick);
    };
    this.raf = requestAnimationFrame(tick);
  }

  stop(): void {
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
  }

  reset(): void {
    this.samples.reset();
  }

  stats(): { average: number; worst: number } | null {
    const average = this.samples.average;
    const worst = this.samples.min;
    if (average === null || worst === null) return null;
    return { average, worst };
  }
}
