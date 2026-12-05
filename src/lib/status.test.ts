import { describe, expect, it } from "vitest";

import {
  COMPLETED,
  countAudit,
  IDLE,
  INSPECTING,
  deriveStatus,
  dropTarget,
  formatFingerprint,
  isErrorLine,
  phaseOf,
  resolveAlias,
  signingReady,
  summarize,
  type StatusInput,
} from "./status";
import type { Bundle, Device } from "./types";

const bundle: Bundle = {
  kind: "aab",
  path: "/tmp/app.aab",
  name: "app.aab",
  sizeLabel: "1.0 MB",
  package: "com.example.app",
  version: "1.2.0",
  versionCode: "12",
  appName: "Example",
  savedSigning: null,
};

const device: Device = {
  serial: "abc",
  state: "device",
  model: "Pixel_8",
  name: "Pixel 8",
  statusLabel: "abc",
  ready: true,
};

const ready: StatusInput = {
  busy: false,
  progress: IDLE,
  error: null,
  result: null,
  filePending: false,
  hasBundle: true,
  scanning: false,
  hasDevice: true,
  summary: "s",
};

describe("phaseOf", () => {
  it("maps install stages onto the three-step stepper", () => {
    expect(phaseOf("idle")).toBe(0);
    expect(phaseOf("resigning")).toBe(1);
    expect(phaseOf("building")).toBe(2);
    expect(phaseOf("installing")).toBe(3);
    expect(phaseOf("completed")).toBe(4);
    expect(phaseOf("failed")).toBe(0);
  });
  it("skips the signing and APK Set steps for APK installs", () => {
    expect(phaseOf("tools", "apk")).toBe(1);
    expect(phaseOf("installing", "apk")).toBe(2);
    expect(phaseOf("completed", "apk")).toBe(3);
  });
});

describe("summarize", () => {
  it("returns null without a bundle", () => {
    expect(summarize(null, device)).toBeNull();
  });
  it("names the app, its version and the target device", () => {
    expect(summarize(bundle, device)).toBe("Example 1.2.0 (12)，目标 Pixel 8");
  });
  it("falls back to the package, then the file name", () => {
    expect(summarize({ ...bundle, appName: null }, null)).toBe("com.example.app 1.2.0 (12)");
    expect(
      summarize({ ...bundle, appName: null, package: null, version: null, versionCode: null }, null),
    ).toBe("app.aab");
  });
});

describe("signingReady", () => {
  it("accepts debug signing unconditionally", () => {
    expect(signingReady("debug", null, "", "")).toBe(true);
  });
  it("requires keystore, alias and password for custom signing", () => {
    expect(signingReady("custom", "/k.jks", "  ", "pw")).toBe(false);
    expect(signingReady("custom", "/k.jks", "key", "")).toBe(false);
    expect(signingReady("custom", null, "key", "pw")).toBe(false);
    expect(signingReady("custom", "/k.jks", "key", "pw")).toBe(true);
  });
});

describe("deriveStatus", () => {
  it("reports readiness when every step is complete", () => {
    expect(deriveStatus(ready)).toEqual({ tone: "ready", title: "准备就绪", detail: "s" });
  });
  it("prioritises a running task over a stale error", () => {
    const status = deriveStatus({
      ...ready,
      busy: true,
      error: "old",
      progress: { stage: "building", label: "生成 APK Set", percent: 70 },
    });
    expect(status.tone).toBe("busy");
    expect(status.title).toBe("生成 APK Set");
  });
  it("treats bundle inspection as busy", () => {
    expect(deriveStatus({ ...ready, progress: INSPECTING }).tone).toBe("busy");
  });
  it("shows completion with the result text", () => {
    expect(deriveStatus({ ...ready, progress: COMPLETED, result: "done" })).toEqual({
      tone: "success",
      title: "安装完成",
      detail: "done",
    });
  });
  it("shows an idle error ahead of readiness hints", () => {
    expect(deriveStatus({ ...ready, hasBundle: false, error: "bad settings" }).tone).toBe(
      "danger",
    );
  });
  it("walks through missing prerequisites in order", () => {
    expect(deriveStatus({ ...ready, hasBundle: false, scanning: true }).title).toBe(
      "请选择 APK 或 AAB 文件",
    );
    expect(deriveStatus({ ...ready, scanning: true }).title).toBe("正在检测目标设备");
    expect(deriveStatus({ ...ready, hasDevice: false })).toEqual({
      tone: "neutral",
      title: "请连接并选择已授权的设备",
      detail: "在右上角选择目标设备",
    });
  });
});

describe("dropTarget", () => {
  it("routes .aab and .apk files to the bundle slot case-insensitively", () => {
    expect(dropTarget("/x/App.AAB")).toBe("bundle");
    expect(dropTarget("C:\\QA Builds\\App.APK")).toBe("bundle");
    expect(dropTarget("/x/release.jks")).toBe("keystore");
  });
});

describe("isErrorLine", () => {
  it("flags common failure wording", () => {
    expect(isErrorLine("安装失败：INSTALL_FAILED_UPDATE_INCOMPATIBLE")).toBe(true);
    expect(isErrorLine("Exception in thread main")).toBe(true);
    expect(isErrorLine("生成 APK Set")).toBe(false);
  });
});

describe("resolveAlias", () => {
  it("keeps the current alias when the keystore contains it", () => {
    expect(resolveAlias("b", ["a", "b"])).toBe("b");
  });
  it("auto-selects the only alias", () => {
    expect(resolveAlias("old", ["upload"])).toBe("upload");
    expect(resolveAlias("", ["upload"])).toBe("upload");
  });
  it("asks the user to choose among several unknown aliases", () => {
    expect(resolveAlias("old", ["a", "b"])).toBe("");
  });
  it("clears the alias for a keystore without signing keys", () => {
    expect(resolveAlias("old", [])).toBe("");
  });
});

describe("formatFingerprint", () => {
  it("groups hex bytes with colons", () => {
    expect(formatFingerprint("AABBCC")).toBe("AA:BB:CC");
  });
});

describe("countAudit", () => {
  it("tallies checks by status", () => {
    const check = (status: "pass" | "warn" | "fail" | "info") => ({
      id: status,
      title: status,
      status,
      summary: "",
      metrics: [],
      items: [],
    });
    expect(
      countAudit({ checks: [check("fail"), check("pass"), check("pass"), check("info")] }),
    ).toEqual({ fail: 1, warn: 0, pass: 2, info: 1 });
  });
});
