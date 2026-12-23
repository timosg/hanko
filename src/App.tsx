import { useState, type ReactNode } from "react";
import { MotionConfig } from "motion/react";
import { FileCode2Icon } from "lucide-react";
import type { ProfileView } from "@/api";
import { FoundDetail } from "@/FoundDetail";
import { NewFolder } from "@/NewFolder";
import { ProfileDetail, SheetHeader, spring } from "@/ProfileDetail";
import { FoldersPage } from "@/pages/FoldersPage";
import { GitConfigPage } from "@/pages/GitConfigPage";
import { Brand } from "@/components/brand";
import { ErrorPanel, parseError } from "@/components/error-panel";
import { Button } from "@/components/ui/button";
import { Centered } from "@/components/centered";
import { RefreshButton } from "@/components/page-heading";
import { Section } from "@/components/section";
import { CliDetails, WrapperDetails } from "@/components/wrapper-setup";
import { UninstallSection } from "@/components/uninstall";
import { ResponsiveDialog } from "@/components/responsive-dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useAppData } from "@/lib/app-data";

type Sheet = { kind: "new" } | { kind: "found"; condition: string } | { kind: "profile"; id: string; login?: boolean } | { kind: "rules" } | null;

export default function App() {
  const data = useAppData();
  const { profiles, overview } = data;
  const [sheet, setSheet] = useState<Sheet>(null);
  const selected = sheet?.kind === "profile" ? profiles.find((p) => p.id === sheet.id) : undefined;
  const found = sheet?.kind === "found" ? overview?.rules.find((r) => r.adoptable && r.condition === sheet.condition) : undefined;
  const sheetOpen = !!sheet && (sheet.kind === "profile" ? !!selected : sheet.kind === "found" ? !!found : true);
  // Wait for profiles and the ~/.gitconfig overview so the centered column doesn't jump.
  const ready = data.loaded && !!overview && !data.loadError;
  const failed = data.loaded && !!data.loadError;

  const openSheet = (s: NonNullable<Sheet>) => setSheet(s);
  const closeSheet = () => setSheet(null);

  const openProfile = (p: ProfileView) => openSheet({ kind: "profile", id: p.id });
  const onSaved = async (p: ProfileView) => {
    await data.reloadProfiles();
    openProfile(p);
  };
  const onDeleted = async () => {
    // Close first so the dialog animates out with its content instead of going blank.
    setSheet(null);
    await data.reloadProfiles();
  };

  let sheetBody: ReactNode = null;
  let sheetLabel = "";
  if (sheet?.kind === "new") {
    sheetLabel = "Neuer Ordner";
    sheetBody = (
      <NewFolder
        defaultName={overview?.global.name}
        globalKey={overview?.global.sshKey}
        profiles={profiles}
        onCreated={() => {
          data.reloadProfiles();
          data.reloadGlobals();
        }}
        onAuth={data.updateAuth}
        onOpen={openProfile}
        onClose={closeSheet}
      />
    );
  } else if (selected) {
    sheetLabel = `Ordner ${selected.name}`;
    sheetBody = (
      <ProfileDetail
        key={selected.id}
        profile={selected}
        profiles={profiles}
        startLogin={sheet?.kind === "profile" && sheet.login}
        onSaved={onSaved}
        onDeleted={onDeleted}
        onChanged={data.reloadProfiles}
        onAuth={(id, st) => {
          data.updateAuth(id, st);
          data.reloadGlobals();
        }}
        globalHosts={data.globalHosts}
        onClose={closeSheet}
      />
    );
  } else if (found) {
    sheetLabel = `Ordner ${found.directory}`;
    sheetBody = <FoundDetail key={found.condition} rule={found} onAdopted={onSaved} onClose={closeSheet} />;
  } else if (sheet?.kind === "rules") {
    sheetLabel = "Technische Details";
    sheetBody = (
      <>
        <SheetHeader title="Technische Details" sub="~/.gitconfig" onClose={closeSheet}>
          <RefreshButton onRefresh={data.reloadOverview} />
        </SheetHeader>
        <ScrollArea className="min-h-0 flex-1">
          <div className="mx-auto max-w-2xl p-5">
            <Section title="hanko im Terminal" className="mb-6">
              <CliDetails status={data.wrapper} onChange={data.setWrapper} />
            </Section>
            <Section title="glab und gh pro Ordner" className="mb-6">
              <WrapperDetails status={data.wrapper} onChange={data.setWrapper} />
            </Section>
            <GitConfigPage overview={overview} profiles={profiles} onOpenFound={(condition) => openSheet({ kind: "found", condition })} onOpenProfile={(id) => openSheet({ kind: "profile", id })} />
            <Section title="hanko entfernen" className="mt-8 border-t pt-5">
              <UninstallSection onDone={data.reloadAll} />
            </Section>
          </div>
        </ScrollArea>
      </>
    );
  }

  return (
    <MotionConfig reducedMotion="user" transition={spring}>
      <TooltipProvider delay={300}>
        <div className="relative isolate flex h-full flex-col overflow-clip">
          {/* Fixed top row, outside the scroll area, so it never moves. Same width and padding
              as the page column. In the app it also leaves room for the macOS traffic lights
              and drags the window. */}
          <div data-tauri-drag-region inert={sheetOpen} className="shrink-0 pt-5 tauri:pt-10">
            <nav data-tauri-drag-region className="mx-auto flex max-w-4xl items-center justify-between gap-6 px-8">
              <Brand />
              {ready && (
                <button
                  onClick={() => openSheet({ kind: "rules" })}
                  className="flex items-center gap-1.5 rounded-md px-2 py-1 text-[0.82rem] text-muted-foreground outline-none hover:text-foreground focus-visible:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <FileCode2Icon className="size-3.5" /> ~/.gitconfig
                </button>
              )}
            </nav>
          </div>

          {/* While the sheet is open the page behind it is inert: no focus, no clicks, hidden from screen readers. */}
          <ScrollArea className="min-h-0 flex-1" inert={sheetOpen}>
            {failed && (
              <Centered className="max-w-xl px-8 pt-8 pb-14">
                <div className="flex flex-col gap-4">
                  <ErrorPanel error={parseError(data.loadError!, "hanko konnte deine Git-Einstellungen nicht lesen")} />
                  <div className="flex items-center gap-2">
                    <Button onClick={data.reloadAll} disabled={data.refreshing}>
                      Erneut versuchen
                    </Button>
                    <p className="text-[0.85rem] text-muted-foreground">Meist hilft es, ~/.gitconfig zu korrigieren oder die Command Line Tools zu installieren (xcode-select --install).</p>
                  </div>
                </div>
              </Centered>
            )}
            {ready && (
              <Centered className="max-w-4xl px-8 pt-8 pb-14">
                <FoldersPage
                  data={data}
                  onRefresh={data.reloadAll}
                  onOpen={(id, login) => openSheet({ kind: "profile", id, login })}
                  onNew={() => openSheet({ kind: "new" })}
                  onOpenFound={(condition) => openSheet({ kind: "found", condition })}
                />
              </Centered>
            )}
          </ScrollArea>

          <ResponsiveDialog open={sheetOpen} onClose={closeSheet} label={sheetLabel}>
            {sheetBody}
          </ResponsiveDialog>
        </div>
        <Toaster position="bottom-right" richColors closeButton toastOptions={{ className: "text-xs" }} />
      </TooltipProvider>
    </MotionConfig>
  );
}
