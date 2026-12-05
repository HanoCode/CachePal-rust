import { Call as $Call, CancellablePromise as $CancellablePromise } from "@wailsio/runtime";

export function Export(path: string): $CancellablePromise<{ ok: boolean; path?: string; error?: string }> {
    return $Call.ByID(4100000030, path);
}

export function Import(path: string): $CancellablePromise<{ ok: boolean; snapshot?: unknown; error?: string }> {
    return $Call.ByID(4100000031, path);
}
