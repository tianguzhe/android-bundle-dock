import { FileUpIcon, LoaderCircleIcon, PackageIcon } from "lucide-react";

import { IconTile, Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { versionLabel } from "@/lib/status";
import { cn } from "@/lib/utils";

export function BundleStep({ app }: { app: Installer }) {
  const { bundle, editable } = app;
  const inspecting = app.progress.stage === "inspecting";
  const dragging = app.dragTarget === "bundle";

  return (
    <Step
      number={1}
      title="应用包"
      done={!!bundle}
      trailing={
        bundle && (
          <Button
            variant="ghost"
            size="xs"
            className="-mr-2 text-accent-ink"
            disabled={!editable}
            onClick={() => app.pickFile("bundle")}
          >
            更换
          </Button>
        )
      }
    >
      {bundle ? (
        <div
          className={cn(
            "flex items-center gap-3 rounded-lg border bg-muted px-3 py-3.5 transition-colors",
            dragging && "bg-accent",
          )}
        >
          <IconTile>
            <PackageIcon />
          </IconTile>
          <div className="flex min-w-0 flex-1 flex-col">
            <Hint
              content={
                <>
                  <div className="font-medium">{bundle.name}</div>
                  <div className="opacity-70">{bundle.path}</div>
                </>
              }
            >
              <span className="truncate text-title font-semibold">
                {bundle.appName ?? bundle.name}
              </span>
            </Hint>
            <span className="truncate font-mono text-small text-muted-foreground select-text">
              {bundle.package ?? "未知包名"}
            </span>
            <span className="mt-1 flex items-baseline gap-2 text-small">
              <span className="font-mono select-text">{versionLabel(bundle) ?? "无版本号"}</span>
              <span className="text-muted-foreground">{bundle.sizeLabel}</span>
            </span>
          </div>
        </div>
      ) : (
        <button
          type="button"
          disabled={!editable}
          onClick={() => app.pickFile("bundle")}
          className={cn(
            "bundle-drop flex h-[132px] cursor-pointer flex-col items-center justify-center gap-2.5 rounded-lg border border-dashed border-input bg-muted transition-colors outline-none",
            "hover:border-accent-ink focus-visible:ring-[3px] focus-visible:ring-ring disabled:cursor-default disabled:opacity-60",
            dragging && "border-accent-ink bg-accent bg-none",
          )}
        >
          <IconTile className="size-10">
            {inspecting ? <LoaderCircleIcon className="animate-spin" /> : <FileUpIcon />}
          </IconTile>
          <span className="flex flex-col items-center">
            <span className="text-body font-semibold">
            {inspecting ? "正在读取应用包…" : dragging ? "松开以载入" : "拖入 .apk 或 .aab 文件"}
            </span>
            {!inspecting && <span className="text-small text-muted-foreground">或点击选择</span>}
          </span>
        </button>
      )}
    </Step>
  );
}
