import { Call as $Call, CancellablePromise as $CancellablePromise } from "@wailsio/runtime";
import type * as $models from "./models.js";

export function Snapshot(): $CancellablePromise<$models.BehaviorMonitorSnapshotDTO> {
    return $Call.ByID(4100000020);
}
