import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import ts from "typescript";

const require = createRequire(import.meta.url);
function load(relative, overrides = {}) {
  const path = new URL(relative, import.meta.url);
  const source = readFileSync(path, "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  });
  const module = { exports: {} };
  new Function("require", "module", "exports", outputText)(
    (name) => overrides[name] ?? require(name), module, module.exports,
  );
  return module.exports;
}

const keys = load("../src/lib/selectionKeys.ts");
const { useChildStore, dirCacheKey } = load("../src/stores/childStore.ts", { "@/lib/selectionKeys": keys });
const child = (key, name = key) => ({ key, name, path: key, isDir: false, sizeBytes: 10, itemCount: 1 });

test("子项选择规则索引按不可变集合复用", () => {
  const selected = new Set(["whole", keys.childKey("rule", "/a"), keys.childKey("rule", "/b")]);
  const first = keys.selectedChildRuleIds(selected);
  assert.deepEqual([...first], ["rule"]);
  assert.equal(first, keys.selectedChildRuleIds(selected));
  assert.notEqual(first, keys.selectedChildRuleIds(new Set(selected)));
});

test("子层替换只改变对应规则，删除旧项并保持其他层贡献", () => {
  const store = useChildStore;
  store.getState().clear();
  store.getState().setDirKids("a", "", [child("root")]);
  store.getState().setDirKids("a", "/dir", [child("nested")]);
  store.getState().setDirKids("b", "", [child("other")]);
  const before = store.getState();
  store.getState().setDirKids("a", "/dir", [child("new")]);
  const after = store.getState();
  assert.deepEqual(after.kids.a.map((c) => c.key), ["root", "new"]);
  assert.equal(after.kids.b, before.kids.b);
  assert.equal(after.dirLists[dirCacheKey("a", "")], before.dirLists[dirCacheKey("a", "")]);
});

test("同键多层去重，移除一层后恢复另一层的值", () => {
  const store = useChildStore;
  store.getState().clear();
  store.getState().setDirKids("a", "", [child("same", "root")]);
  store.getState().setDirKids("a", "/dir", [child("same", "nested")]);
  store.getState().setDirKids("a", "", [child("same", "root-new")]);
  assert.equal(store.getState().kids.a[0].name, "nested");
  store.getState().setDirKids("a", "/dir", []);
  assert.equal(store.getState().kids.a[0].name, "root-new");
  store.getState().clear();
  store.getState().setKids("a", [child("reset")]);
  assert.deepEqual(store.getState().kids.a.map((c) => c.key), ["reset"]);
});
