// CachePal Rust audit service binding.
import { Call as $Call, CancellablePromise as $CancellablePromise } from "@wailsio/runtime";
import type * as $models from "./models.js";

export function Matrix(): $CancellablePromise<$models.PermissionMatrixDTO[]> {
    return $Call.ByID(4100000001);
}

export function List(): $CancellablePromise<$models.AuditListDTO> {
    return $Call.ByID(4100000002);
}

export function Clear(): $CancellablePromise<{ ok: boolean; error?: string }> {
    return $Call.ByID(4100000003);
}
