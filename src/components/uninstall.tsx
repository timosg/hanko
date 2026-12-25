// "Remove hanko completely": shows exactly what will be undone, does it, and reports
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
          Undoes everything hanko changed on this Mac, so that you can simply delete the program afterwards. SSH keys and backups stay.
        </Muted>
        <Button variant="outline" size="sm" className="text-destructive" onClick={start}>
          <TrashIcon /> Remove hanko completely…
        </Button>
      </div>

      <AlertDialog open={open} onOpenChange={(o) => !busy && (o ? setOpen(true) : close())}>
        <AlertDialogContent className="max-h-[85vh] overflow-y-auto data-[size=default]:sm:max-w-lg">
          <AlertDialogHeader className="text-left sm:text-left">
            <AlertDialogTitle>{report ? "hanko is removed" : "Remove hanko completely?"}</AlertDialogTitle>
            <AlertDialogDescription render={<div />} className="flex flex-col gap-3 text-left">
              {error && <ErrorPanel error={parseError(error, "Could not remove hanko")} />}
              {!report && !plan && !error && (
                <span className="flex items-center gap-2">
                  <Spinner /> Checking what hanko changed…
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
                  Close
                </Button>
                <Button onClick={() => api.quitApp()}>Quit hanko</Button>
              </>
            ) : (
              <>
                <Button variant="outline" disabled={busy} onClick={() => setOpen(false)}>
                  Cancel
                </Button>
                <Button variant="destructive" disabled={!plan || busy} onClick={run}>
                  {busy && <Spinner />} Remove everything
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
      <span>{nothing ? "hanko changed nothing in your configuration. Only its own data folder is left to delete." : "This will happen. hanko makes a backup before each change:"}</span>
      <ul className="flex flex-col gap-1.5">
        {plan.restoreRules.map(([dir, file]) => (
          <Item key={dir}>
            {code(dir)} uses your own rule with {code(file)} again, as before hanko
          </Item>
        ))}
        {plan.gitconfigBlock && <Item>Remove the hanko block from {code("~/.gitconfig")}. Other folders then use your default identity</Item>}
        {plan.managedFiles.map((f) => (
          <Item key={f}>Delete {code(f)}</Item>
        ))}
        {plan.logins.map((l) => (
          <Item key={`${l.folder}:${l.cli}`}>
            Sign out of {l.cli} in “{l.folder}” ({l.host}) and remove the token from the keychain
          </Item>
        ))}
        {plan.shellBlock && <Item>Remove the hanko block from the startup files of the shell</Item>}
        {plan.wrapper && <Item>Delete the wrappers for glab and gh</Item>}
        <Item>Delete {code(plan.dataDir)} (list of folders, settings)</Item>
      </ul>
      {plan.sshKeys.length > 0 && (
        <span className="flex flex-col gap-1">
          <span>These stay, because you may have added them to GitLab or GitHub:</span>
          <ul className="flex flex-col gap-1">
            {plan.sshKeys.map((k) => (
              <Item key={k} icon={<KeyRoundIcon />}>
                {code(k)}
              </Item>
            ))}
          </ul>
        </span>
      )}
      <span>Backups ({code("~/.gitconfig.bak-…")}, {code("~/.zshrc.bak-…")}) stay too.</span>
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
      {report.backups.length > 0 && <span>Backups: {report.backups.map((b, i) => <span key={b}>{i > 0 && ", "}{code(b)}</span>)}</span>}
      {report.keptSshKeys.length > 0 && <span>Kept: {report.keptSshKeys.map((k, i) => <span key={k}>{i > 0 && ", "}{code(k)}</span>)}</span>}
      <span className="font-medium text-foreground">
        {report.errors.length ? "Almost everything is done, see above. " : ""}You can now quit hanko and move it to the Trash. New terminal windows use the normal
        glab and gh configuration again.
      </span>
    </>
  );
}
