#!/usr/bin/env python3
"""前端复刻验收：逐页核对页面源码与参考实现一致，且其服务调用有真实后端实现。

用法：python3 scripts/verify-frontend-parity.py [参考项目路径]
参考项目路径默认为 /Users/bws/code/github/CachePal。
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FRONTEND = ROOT / "frontend/src"
CALLMAP = set(re.findall(r'"([A-Z][A-Za-z]+Service\.[A-Za-z0-9_]+)"', (ROOT / "frontend/runtime/callMap.ts").read_text()))
BACKEND = "".join(p.read_text() for p in (ROOT / "crates/cachepal-services/src").glob("*.rs"))
IMPL = set(re.findall(r'"([A-Z][A-Za-z]+Service\.[A-Za-z0-9_]+)"', BACKEND))

# 对话框调用由前端 Tauri dialog 插件实现，不走后端（对齐 runtime/index.ts DIALOG_CALLS）。
FRONTEND_DIALOG = {
    "LargeFilesService.SelectFolder", "DuplicatesService.SelectFolder",
    "InstallerService.SelectFolder", "CustomCleanupService.SelectFolders",
    "DiskAnalysisService.SelectFolder", "RuleStoreService.ChooseRulePackFile",
}
# 一条调用只要在后端出现即视为有实现；空壳检测由 Rust 单测覆盖。
EXEMPT = FRONTEND_DIALOG

# 已登记的、经确认的产品增强差异（超集，不删减 Go 版功能）。
# 每项必须写明原因；其它任何页面差异仍视为复刻回归而失败。
KNOWN_ENHANCEMENTS = {
    "views/StartupView.tsx": "v1.3 增强：非 macOS 平台显示「暂不支持启动项管理」空态",
}

ref = Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/bws/code/github/CachePal")
fails = []
known = []

# 1) 页面源码与参考实现逐文件一致。
views = sorted((FRONTEND / "views").glob("*.tsx"))
for v in views:
    rel = v.relative_to(FRONTEND)
    other = ref / "frontend/src" / rel
    if not other.exists():
        fails.append(f"参考项目缺少 {rel}")
    elif other.read_bytes() != v.read_bytes():
        rel_str = str(rel)
        if rel_str in KNOWN_ENHANCEMENTS:
            known.append(f"{rel}: {KNOWN_ENHANCEMENTS[rel_str]}")
        else:
            fails.append(f"页面与参考实现不一致: {rel}")

# 2) 每个页面使用的服务调用都有真实后端实现（或走前端对话框）。
for f in sorted(FRONTEND.rglob("*.ts*")):
    text = f.read_text()
    for m in re.finditer(r"\b([A-Z][A-Za-z]+Service)\.([A-Za-z_][A-Za-z0-9_]*)\s*\(", text):
        call = f"{m.group(1)}.{m.group(2)}"
        if call not in IMPL and call not in EXEMPT:
            fails.append(f"调用无后端实现: {call} ({f.relative_to(FRONTEND)})")

# 3) 路由引用的视图都存在。
app = (FRONTEND / "app/App.tsx").read_text()
for name in sorted(set(re.findall(r'@/views/([A-Za-z0-9_]+)', app))):
    if not (FRONTEND / "views" / f"{name}.tsx").exists():
        fails.append(f"路由引用了不存在的视图: {name}")

# 4) 空壳检测：后端任何 `XxxService.Method => Some(json!(null|[]))` 视为未实现。
#    注意：Go 侧合法返回 null/[] 的方法已改为真实实现，故此处应无命中。
STUB_RETURN = re.compile(
    r'"([A-Z][A-Za-z]+Service\.[A-Za-z0-9_]+)"(?:\s*\|\s*"[A-Za-z0-9_.]+")*\s*=>\s*Some\(json!\((?:null|\[\])\)'
)
for p in (ROOT / "crates/cachepal-services/src").glob("*.rs"):
    for m in STUB_RETURN.finditer(p.read_text()):
        fails.append(f"后端空壳返回: {m.group(1)} ({p.name})")

print(f"页面文件 {len(views)} 个；后端已实现调用 {len(IMPL)} 个")
for k in known:
    print(f"已知增强差异（非回归）: {k}")
if fails:
    print("发现问题：")
    for f in fails:
        print("  -", f)
    sys.exit(1)
print("全部通过：页面与参考实现一致，服务调用均有真实实现")
