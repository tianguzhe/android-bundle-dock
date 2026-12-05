import { useState } from "react";
import { Toaster } from "sonner";

import { ActionBar } from "@/components/action-bar";
import { BundleStep } from "@/components/bundle-step";
import { ConfirmDialogs } from "@/components/confirm-dialogs";
import { DeviceStep } from "@/components/device-step";
import { LogPanel } from "@/components/log-panel";
import { SettingsDialog } from "@/components/settings-dialog";
import { SigningStep } from "@/components/signing-step";
import { StatusCard } from "@/components/status-card";
import { TitleBar } from "@/components/title-bar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useInstaller } from "@/hooks/use-installer";

export function App() {
  const app = useInstaller();
  const [settingsOpen, setSettingsOpen] = useState(false);

  return (
    <TooltipProvider>
      <div className="flex h-full flex-col">
        <TitleBar app={app} onOpenSettings={() => setSettingsOpen(true)} />
        <main className="flex min-h-0 flex-1">
          {/* Left: the three inputs an install needs, in the order they are chosen. */}
          <aside className="flex w-[360px] shrink-0 flex-col border-r bg-sidebar xl:w-[400px]">
            <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto p-4 pt-5">
              <BundleStep app={app} />
              <DeviceStep app={app} />
              <SigningStep app={app} />
            </div>
            <ActionBar app={app} />
          </aside>
          {/* Right: what is happening now and the raw tool output. */}
          <section className="flex min-w-0 flex-1 flex-col gap-4 p-5">
            <StatusCard app={app} />
            <LogPanel app={app} />
          </section>
        </main>
      </div>
      <SettingsDialog app={app} open={settingsOpen} onOpenChange={setSettingsOpen} />
      <ConfirmDialogs app={app} />
      <Toaster
        theme={app.dark ? "dark" : "light"}
        position="bottom-right"
        richColors
        toastOptions={{ className: "font-sans" }}
      />
    </TooltipProvider>
  );
}
