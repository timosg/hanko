// "hanko vollständig entfernen": shows exactly what will be undone, does it, and reports
// what happened (backups, kept SSH keys, anything that failed).
import { useState, type ReactNode } from "react";
import { CheckIcon, KeyRoundIcon, TrashIcon, TriangleAlertIcon } from "lucide-react";
import { api, errorText, type UninstallPlan, type UninstallReport } from "@/api";
import { Muted } from "@/components/section";
import { Button } from "@/components/ui/button";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Spinner } from "@/components/ui/spinner";
import { ErrorPanel, parseError } from "@/components/error-panel";

export function UninstallSection({ onDone }: { onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const [plan, setPlan] = useState<UninstallPlan | null>(null);
  const [report, setReport] = useState<UninstallReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const start = async () => {
    setOpen(true);
    setPlan(null);
    setReport(null);
    setError(null);
    try {
      setPlan(await api.uninstallPlan());
    } catch (e) {
      setError(errorText(e));
    }
  };

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      // No reload here: every backend read takes hanko's lock and would recreate the data
      // folder that was just deleted. Only if the user keeps using the app (see `close`).
      setReport(await api.uninstallAll());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const close = () => {
    setOpen(false);
    if (report) onDone();
  };

  const nothing =
    plan &&
    !plan.gitconfigBlock &&
    !plan.shellBlock &&
    !plan.wrapper &&
    plan.managedFiles.length === 0 &&
    plan.logins.length === 0;

  return (
    <>
      <div className="flex flex-wrap items-center gap-3">
        <Muted className="min-w-60 flex-1">
          Macht alles rückgängig, was hanko auf diesem Mac geändert hat, damit du das Programm danach einfach löschen kannst. SSH-Schlüssel und Sicherungen
          bleiben.
        </Muted>
        <Button variant="outline" size="sm" className="text-destructive" onClick={start}>
          <TrashIcon /> hanko vollständig entfernen …
        </Button>
      </div>

      <AlertDialog open={open} onOpenChange={(o) => !busy && (o ? setOpen(true) : close())}>
        <AlertDialogContent className="max-h-[85vh] overflow-y-auto data-[size=default]:sm:max-w-lg">
          <AlertDialogHeader className="text-left sm:text-left">
            <AlertDialogTitle>{report ? "hanko ist entfernt" : "hanko vollständig entfernen?"}</AlertDialogTitle>
            <AlertDialogDescription render={<div />} className="flex flex-col gap-3 text-left">
              {error && <ErrorPanel error={parseError(error, "Entfernen fehlgeschlagen")} />}
              {!report && !plan && !error && (
                <span className="flex items-center gap-2">
                  <Spinner /> Prüfe, was hanko geändert hat …
                </span>
              )}
              {!report && plan && <PlanList plan={plan} nothing={!!nothing} />}
              {report && <ReportList report={report} />}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            {report ? (
              <>
                <Button variant="outline" onClick={close}>
                  Schließen
                </Button>
                <Button onClick={() => api.quitApp()}>hanko beenden</Button>
              </>
            ) : (
              <>
                <Button variant="outline" disabled={busy} onClick={() => setOpen(false)}>
                  Abbrechen
                </Button>
                <Button variant="destructive" disabled={!plan || busy} onClick={run}>
                  {busy && <Spinner />} Alles entfernen
                </Button>
              </>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

function Item({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <li className="flex items-start gap-1.5 [overflow-wrap:anywhere] [&_svg]:mt-[0.2em] [&_svg]:size-3.5 [&_svg]:shrink-0">
      {icon ?? <span className="mt-[0.55em] size-1 shrink-0 rounded-full bg-current" />}
      <span className="min-w-0">{children}</span>
    </li>
  );
}

const code = (s: string) => <code className="font-mono text-[0.8rem] text-foreground">{s}</code>;

function PlanList({ plan, nothing }: { plan: UninstallPlan; nothing: boolean }) {
  return (
    <>
      <span>{nothing ? "hanko hat an deiner Konfiguration nichts geändert. Es bleibt nur hankos eigener Datenordner zu löschen." : "Das passiert, jeweils mit Sicherung vorher:"}</span>
      <ul className="flex flex-col gap-1.5">
        {plan.restoreRules.map(([dir, file]) => (
          <Item key={dir}>
            {code(dir)} nutzt wieder deine eigene Regel mit {code(file)}, wie vor hanko
          </Item>
        ))}
        {plan.gitconfigBlock && <Item>hanko-Block aus {code("~/.gitconfig")} entfernen. Andere Ordner nutzen danach deine Standard-Identität</Item>}
        {plan.managedFiles.map((f) => (
          <Item key={f}>{code(f)} löschen</Item>
        ))}
        {plan.logins.map((l) => (
          <Item key={`${l.folder}:${l.cli}`}>
            {l.cli} in „{l.folder}“ abmelden ({l.host}), Token aus dem Schlüsselbund entfernen
          </Item>
        ))}
        {plan.shellBlock && <Item>hanko-Block aus den Startdateien der Shell entfernen</Item>}
        {plan.wrapper && <Item>Startskripte für glab und gh löschen</Item>}
        <Item>{code(plan.dataDir)} löschen (Ordnerliste, Einstellungen)</Item>
      </ul>
      {plan.sshKeys.length > 0 && (
        <span className="flex flex-col gap-1">
          <span>Bleiben, weil sie vielleicht schon bei GitLab oder GitHub eingetragen sind:</span>
          <ul className="flex flex-col gap-1">
            {plan.sshKeys.map((k) => (
              <Item key={k} icon={<KeyRoundIcon />}>
                {code(k)}
              </Item>
            ))}
          </ul>
        </span>
      )}
      <span>Sicherungen ({code("~/.gitconfig.bak-…")}, {code("~/.zshrc.bak-…")}) bleiben ebenfalls.</span>
    </>
  );
}

function ReportList({ report }: { report: UninstallReport }) {
  return (
    <>
      <ul className="flex flex-col gap-1.5">
        {report.done.map((d) => (
          <Item key={d} icon={<CheckIcon className="text-emerald-600" />}>
            {d}
          </Item>
        ))}
        {report.errors.map((e) => (
          <Item key={e} icon={<TriangleAlertIcon className="text-amber-600" />}>
            {e}
          </Item>
        ))}
      </ul>
      {report.backups.length > 0 && <span>Sicherungen: {report.backups.map((b, i) => <span key={b}>{i > 0 && ", "}{code(b)}</span>)}</span>}
      {report.keptSshKeys.length > 0 && <span>Behalten: {report.keptSshKeys.map((k, i) => <span key={k}>{i > 0 && ", "}{code(k)}</span>)}</span>}
      <span className="font-medium text-foreground">
        {report.errors.length ? "Fast alles erledigt, siehe oben. " : ""}Du kannst hanko jetzt beenden und in den Papierkorb ziehen. Neue Terminal-Fenster nutzen
        wieder die normale glab- und gh-Konfiguration.
      </span>
    </>
  );
}
