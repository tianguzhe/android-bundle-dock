import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { Toaster, toast } from "sonner";

import { ActionBar } from "@/components/action-bar";
import { AuditPanel } from "@/components/audit-panel";
import { BundleStep } from "@/components/bundle-step";
import { ConfirmDialogs } from "@/components/confirm-dialogs";
import { LogPanel } from "@/components/log-panel";
import { PanelTabs } from "@/components/panel-tabs";
import { SettingsDialog } from "@/components/settings-dialog";
import { SigningStep } from "@/components/signing-step";
import { StatusBand } from "@/components/status-band";
import { Panel } from "@/components/step";
import { TitleBar } from "@/components/title-bar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useInstaller } from "@/hooks/use-installer";
import * as api from "@/lib/api";
import { cn } from "@/lib/utils";

export function App() {
  const app = useInstaller();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [roomDropOpen, setRoomDropOpen] = useState(false);
  const tabs = <PanelTabs app={app} />;

  useEffect(() => {
    const registration = listen<boolean>("roomdrop-visibility", (event) => {
      setRoomDropOpen(event.payload);
    });
    return () => {
      registration.then((unlisten) => unlisten()).catch(console.error);
    };
  }, []);

  const toggleRoomDrop = useCallback(() => {
    api
      .toggleRoomDrop()
      .then((visible) => setRoomDropOpen(visible))
      .catch((reason) => toast.error(api.errorMessage(reason)));
  }, []);

  return (
    <TooltipProvider>
      <div className="flex h-full flex-col">
        <TitleBar
          app={app}
          roomDropOpen={roomDropOpen}
          onToggleRoomDrop={toggleRoomDrop}
          onOpenSettings={() => setSettingsOpen(true)}
        />
        <main className="flex min-h-0 flex-1 gap-4 px-4 pb-4">
          {/* Inputs, in the order they are chosen; the device sits in the title bar. */}
          <aside className="flex w-[clamp(19rem,32vw,23rem)] shrink-0 flex-col gap-3">
            {/* Padding keeps panel shadows from being clipped by the scroller. */}
            <div className="-m-1 flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-1">
              <BundleStep app={app} />
              <SigningStep app={app} />
            </div>
            <ActionBar app={app} />
          </aside>
          {/* Outcome: what is happening now, then Play readiness or raw output. */}
          <section className="flex min-w-0 flex-1 flex-col gap-4">
            <StatusBand app={app} />
            <Panel className="min-h-0 flex-1 overflow-hidden">
              {!app.apkMode && (
                <div
                  className={cn(
                    "flex min-h-0 flex-1 flex-col",
                    app.panel !== "audit" && "hidden",
                  )}
                >
                  <AuditPanel app={app} tabs={tabs} />
                </div>
              )}
              <div
                className={cn(
                  "flex min-h-0 flex-1 flex-col",
                  app.panel !== "logs" && "hidden",
                )}
              >
                <LogPanel app={app} tabs={tabs} active={app.panel === "logs"} />
              </div>
            </Panel>
          </section>
        </main>
      </div>
      <SettingsDialog app={app} open={settingsOpen} onOpenChange={setSettingsOpen} />
      <ConfirmDialogs app={app} />
      <Toaster theme={app.dark ? "dark" : "light"} position="bottom-right" />
    </TooltipProvider>
  );
}
