import { Call as $Call, CancellablePromise as $CancellablePromise } from "@wailsio/runtime";
import type * as $models from "./models.js";

export function Environments(roots: string[] | null): $CancellablePromise<$models.EnvironmentReportDTO> {
    return $Call.ByID(4100000010, roots);
}
