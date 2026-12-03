import { UpdateService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 更新状态，与 Go 端 UpdateStatusDTO 一一对应。 */
export interface UpdateStatus {
  state: "idle" | "checking" | "latest" | "found" | "downloading" | "ready" | "error" | "dev";
  current: string;
  latest: string;
  notes: string;
  releaseUrl: string;
  done: number;
  total: number;
  error: string;
  checkedAt: string;
  canSelfUpdate: boolean;
}

/** 读取当前更新状态（不触发检查）。 */
export async function getUpdateStatus(): Promise<UpdateStatus> {
  return (await UpdateService.Status()) as unknown as UpdateStatus;
}

/** 向更新源检查新版本。 */
export async function checkForUpdate(): Promise<UpdateStatus> {
  return (await UpdateService.Check()) as unknown as UpdateStatus;
}

/** 开始下载已发现的新版本（后台进行）。 */
export async function downloadUpdate(): Promise<UpdateStatus> {
  return (await UpdateService.Download()) as unknown as UpdateStatus;
}

/** 安装已下载的新版本并重启；返回空字符串表示成功，否则为错误信息。 */
export async function applyUpdate(): Promise<string> {
  return (await UpdateService.Apply()) as unknown as string;
}
