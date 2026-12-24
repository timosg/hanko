// One folder on a single page: status with the fix for each light, the settings, and the
// technical details folded away.
import { useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { CheckIcon, ChevronRightIcon, CopyIcon, FolderGit2Icon, FolderIcon, ServerIcon, KeyRoundIcon, LogInIcon, ShieldCheckIcon, Trash2Icon, XIcon } from "lucide-react";
import { toast } from "sonner";
import { api, errorText, forgeInfo, type AuthStatus, type ProfileView } from "@/api";
import { ProfileForm } from "@/ProfileForm";
import { CodeBlock } from "@/components/code-block";
import { ConfirmButton } from "@/components/confirm-button";
import { Muted, Section } from "@/components/section";
import { PassphraseHint } from "@/components/passphrase-hint";
import { Seal } from "@/components/seal";
import { StatusDot, type DotState } from "@/components/status-dot";
import { FolderLogin } from "@/components/folder-login";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Spinner } from "@/components/ui/spinner";
import { useAction } from "@/lib/use-action";
import { useProfileStatus } from "@/lib/use-profile-status";
import { cn } from "@/lib/utils";

export const spring = { type: "spring", stiffness: 500, damping: 38 } as const;

/** Title row of a sheet with its close button. */
export function SheetHeader({ title, sub, seal, onClose, children }: { title: ReactNode; sub?: ReactNode; seal?: ReactNode; onClose: () => void; children?: ReactNode }) {
  return (
    <header className="flex min-h-16 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-dashed px-5 py-3">
      <div className="flex min-w-32 flex-1 items-center gap-3">
        {seal}
        <div className="flex min-w-0 flex-col gap-0.5">
          <h1 className="truncate font-serif text-[1.3rem] leading-tight font-semibold">{title}</h1>
          {sub && <span className="truncate text-[0.85rem] text-muted-foreground">{sub}</span>}
        </div>
      </div>
      <div className="ml-auto flex items-center gap-1">
        {children}
        <Button size="icon-sm" variant="ghost" aria-label="Schließen" onClick={onClose}>
          <XIcon />
        </Button>
      </div>
    </header>
  );
}

export function ProfileDetail(props: {
  profile: ProfileView;
  /** Open with the login form showing (the card's "Anmelden"). */
  startLogin?: boolean;
  /** All profiles, to show which other folders share this login. */
  profiles: ProfileView[];
  onSaved: (p: ProfileView) => void;
  onDeleted: () => void;
  onChanged: () => void;
  onAuth: (profileId: string, s: AuthStatus) => void;
  /** Logins still in glab/gh's global config; one for this server is removed on login. */
  globalHosts: AuthStatus[];
  onClose: () => void;
}) {
  const { profile } = props;
  const status = useProfileStatus(profile);
  const { busy, run } = useAction();
  const [loggingIn, setLoggingIn] = useState(!!props.startLogin);
  const [publicKey, setPublicKey] = useState<string | null>(null);
  const [freshKey, setFreshKey] = useState(false);
  const [copied, setCopied] = useState(false);
  const cli = profile.forge ? forgeInfo[profile.forge].cli : null;
  // glab keeps one token per server for all folders; GitHub folders each have their own.
  const shared = props.profiles.filter((p) => p.id !== profile.id && p.forge === "gitlab" && p.forge === profile.forge && p.forgeHost === profile.forgeHost);
  const globalLogin = props.globalHosts.find((h) => h.forge === profile.forge && h.host === profile.forgeHost && (h.authenticated || h.accounts.length > 0));

  const remove = async () => {
    try {
      const res = await api.deleteProfile(profile.id);
      toast.success(`„${profile.name}“ aus hanko entfernt`, {
        description: res.restored ? `Der Ordner läuft wieder über deine eigene Regel mit ${profile.configFile}, wie vor hanko.` : undefined,
      });
      if (res.warning) toast.warning(res.warning);
      props.onDeleted();
    } catch (e) {
      toast.error("Entfernen fehlgeschlagen", { description: errorText(e) });
    }
  };

  const activate = async () => {
    const res = await run(() => api.applyGitConfig(profile.id), "Aktivieren fehlgeschlagen");
    if (res) {
      toast.success("Ordner aktiv", { description: res.backup ? `Sicherung: ${res.backup}` : undefined });
      props.onChanged();
    }
  };

  const generate = async () => {
    const key = await run(() => api.generateSshKey(profile.id), "Schlüssel erzeugen fehlgeschlagen");
    if (key) {
      setPublicKey(key);
      setFreshKey(true);
      toast.success("Schlüssel erzeugt", { description: profile.sshKeyPath });
      status.refreshKey();
    }
  };

  const copy = async () => {
    const key = await run(() => api.copyPublicKey(profile.id), "Kopieren fehlgeschlagen");
    if (key) {
      setPublicKey(key);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  const onLoggedIn = (s: AuthStatus) => {
    status.setAuth(s);
    props.onAuth(profile.id, s);
    setLoggingIn(false);
  };

  const logout = async () => {
    const s = await run(() => api.authLogout(profile.id), "Abmelden fehlgeschlagen");
    if (s) {
      toast.success(`${cli} in „${profile.name}“ abgemeldet`);
      onLoggedIn(s);
    }
  };

  const sshState: DotState = !profile.sshKeyPath ? "skip" : status.keyExists === null ? "loading" : status.keyExists ? "ok" : "warn";
  const authState: DotState = !profile.forge
    ? "skip"
    : status.auth
      ? status.auth.authenticated
        ? "ok"
        : "fail"
      : status.authError && !status.authLoading
        ? "fail"
        : "loading";
  // The check failed: offer a retry and the login, which works without a status.
  const authFailed = !status.auth && !!status.authError && !status.authLoading;

  return (
    <>
      <SheetHeader
        title={profile.name}
        sub={<span className="font-mono text-[0.77rem]">{profile.directory}</span>}
        seal={<Seal name={profile.name} live={profile.applied} size="sm" />}
        onClose={props.onClose}
      >
        <ConfirmButton
          title={`„${profile.name}“ aus hanko entfernen?`}
          description={
            <>
              {profile.configFile && profile.applied
                ? `Der Ordner funktioniert danach weiter wie vor hanko: Die Regel für ${profile.directory} kommt zurück in deinen Teil von ~/.gitconfig und nutzt weiter ${profile.configFile}.`
                : `Repos in ${profile.directory} nutzen danach wieder deine Standard-Identität.`}{" "}
              {!!profile.linked?.length && `Auch ${profile.linked.join(", ")} verliert Identität und Anmeldung dieses Ordners. `}
              {cli
                ? `Der SSH-Schlüssel bleibt erhalten. Die ${cli}-Anmeldung des Ordners wird entfernt; ein Token, das ein anderer Ordner noch nutzt, bleibt im Schlüsselbund.`
                : "Der SSH-Schlüssel bleibt erhalten."}
            </>
          }
          confirmLabel="Entfernen"
          destructive
          size="icon-sm"
          className="text-muted-foreground hover:text-destructive"
          onConfirm={remove}
        >
          <Trash2Icon />
          <span className="sr-only">Entfernen</span>
        </ConfirmButton>
      </SheetHeader>

      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto flex max-w-2xl flex-col gap-7 p-5">
          <Section
            title="Status"
            actions={
              <Button size="sm" variant="outline" onClick={status.runChecks} disabled={status.checking}>
                {status.checking ? <Spinner /> : <ShieldCheckIcon />}
                {status.report ? "Erneut prüfen" : "Alles prüfen"}
              </Button>
            }
          >
            <Scope icon={<FolderIcon />}>Nur für diesen Ordner</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={profile.applied ? "ok" : "warn"}
                icon={<FolderGit2Icon />}
                title={profile.applied ? "Aktiv" : "Noch nicht aktiv"}
                text={
                  profile.applied ? (
                    <>
                      Commits laufen als {profile.gitUserName} · <span className="text-foreground">{profile.gitUserEmail}</span>
                    </>
                  ) : (
                    "Commits in diesem Ordner nutzen noch deine Standard-Identität."
                  )
                }
                action={
                  !profile.applied && (
                    <Button size="sm" onClick={activate} disabled={busy}>
                      {busy && <Spinner />} Aktivieren
                    </Button>
                  )
                }
              />
              <StatusRow
                state={sshState}
                icon={<KeyRoundIcon />}
                title={!profile.sshKeyPath ? "Kein eigener SSH-Schlüssel" : status.keyExists === false ? "SSH-Schlüssel fehlt" : "SSH-Schlüssel"}
                text={!profile.sshKeyPath ? "Es gilt deine normale SSH-Einstellung." : <span className="font-mono">{profile.sshKeyPath}</span>}
                action={
                  status.keyExists === false ? (
                    <Button size="sm" onClick={generate} disabled={busy}>
                      Erzeugen
                    </Button>
                  ) : status.keyExists ? (
                    <Button size="sm" variant="outline" onClick={copy} disabled={busy}>
                      {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
                      {copied ? "Kopiert" : "Public Key"}
                    </Button>
                  ) : null
                }
              >
                <AnimatePresence>
                  {publicKey && (
                    <motion.div initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} className="overflow-hidden">
                      <div className="flex flex-col gap-1.5 pt-2">
                        <code className="selectable rounded bg-muted px-2 py-1.5 font-mono text-[0.77rem] break-all">{publicKey}</code>
                        <Muted>
                          {profile.forgeHost ? `Auf ${profile.forgeHost}` : "Bei deinem Git-Server"} unter Einstellungen → SSH Keys einfügen.
                        </Muted>
                        {freshKey && profile.sshKeyPath && <PassphraseHint keyPath={profile.sshKeyPath} />}
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </StatusRow>
            </ul>

            <Scope icon={<ServerIcon />}>glab/gh-Anmeldung · nur in diesem Ordner</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={authState}
                icon={<LogInIcon />}
                title={!cli ? "Keine Anmeldung" : authFailed ? `${cli}: Status unbekannt` : status.auth?.authenticated ? `${cli}: angemeldet` : `${cli}: nicht angemeldet`}
                text={
                  !cli ? (
                    "Unten unter Einstellungen bei Anmeldung GitLab oder GitHub wählen."
                  ) : authFailed ? (
                    <>
                      Prüfung auf {profile.forgeHost} fehlgeschlagen: <span className="text-foreground">{status.authError}</span>
                    </>
                  ) : status.auth?.authenticated ? (
                    <>
                      als <span className="text-foreground">{status.auth.user ?? "?"}</span> auf {profile.forgeHost}
                    </>
                  ) : (
                    <>auf {profile.forgeHost}</>
                  )
                }
                action={
                  cli &&
                  !loggingIn &&
                  (authFailed ? (
                    <div className="flex gap-1.5">
                      <Button size="sm" variant="outline" onClick={status.refreshAuth}>
                        Erneut prüfen
                      </Button>
                      <Button size="sm" onClick={() => setLoggingIn(true)}>
                        Anmelden
                      </Button>
                    </div>
                  ) : !status.auth ? null : status.auth.authenticated ? (
                    <div className="flex flex-wrap gap-1.5">
                      <Button size="sm" variant="outline" onClick={() => setLoggingIn(true)} disabled={busy}>
                        Konto wechseln
                      </Button>
                      <ConfirmButton
                        title={`${cli} in „${profile.name}“ abmelden?`}
                        description={
                          shared.length > 0
                            ? `Das Token bleibt im Schlüsselbund, solange ${shared.map((p) => p.name).join(", ")} auf demselben Server angemeldet ist. In diesem Ordner ist ${cli} danach nicht mehr angemeldet.`
                            : `Das Token ${profile.forge === "github" ? "des Ordners " : ""}wird aus dem macOS-Schlüsselbund entfernt. In diesem Ordner ist ${cli} danach nicht mehr angemeldet.`
                        }
                        confirmLabel="Abmelden"
                        variant="outline"
                        disabled={busy}
                        onConfirm={logout}
                      >
                        Abmelden
                      </ConfirmButton>
                    </div>
                  ) : (
                    <Button size="sm" onClick={() => setLoggingIn(true)}>
                      Anmelden
                    </Button>
                  ))
                }
              >
                <AnimatePresence initial={false}>
                  {loggingIn && profile.forge && profile.forgeHost && (
                    <motion.div
                      initial={{ opacity: 0, height: 0 }}
                      animate={{ opacity: 1, height: "auto" }}
                      exit={{ opacity: 0, height: 0 }}
                      className="overflow-hidden"
                    >
                      <div className="flex flex-col gap-3 pt-2">
                        {status.auth?.authenticated && (
                          <Muted>
                            Wechselt nur das Konto für {cli}. Name, E-Mail und SSH-Schlüssel des Ordners bleiben.
                            {shared.length > 0 &&
                              ` ${cli} erlaubt pro Server nur ein Konto: Für ein anderes musst du vorher ${shared.map((p) => p.name).join(", ")} abmelden, falls dort angemeldet.`}
                          </Muted>
                        )}
                        <FolderLogin
                          currentUser={status.auth?.authenticated ? status.auth.user : null}
                          profileId={profile.id}
                          forge={profile.forge}
                          host={profile.forgeHost}
                          autoFocus
                          note={
                            globalLogin &&
                            `Deine globale Anmeldung bei ${profile.forgeHost}${globalLogin.user ? ` (${globalLogin.user})` : ""} wird dabei entfernt, damit ${cli} nur noch hier angemeldet ist.`
                          }
                          onLoggedIn={onLoggedIn}
                          onCancel={() => setLoggingIn(false)}
                        />
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </StatusRow>
              {cli && shared.length > 0 && (
                <li className="px-3 py-2 text-[0.85rem] text-muted-foreground">
                  {cli} nutzt pro Server ein Konto für alle Ordner. Ordner auf demselben Server ({shared.map((p) => p.name).join(", ")}) nutzen
                  deshalb dasselbe GitLab-Konto, auch wenn sich jeder Ordner selbst anmeldet.
                </li>
              )}
            </ul>
            <CheckResults status={status} />
          </Section>

          <Section title="Einstellungen">
            <ProfileForm initial={profile} onSaved={props.onSaved} />
          </Section>

          <Details profile={profile} authLines={status.auth?.lines ?? []} testRepo={status.report?.testRepo} />
        </div>
      </ScrollArea>
    </>
  );
}

/** Says how far the rows below reach: this folder only, or every folder on a server. */
export function Scope({ icon, children }: { icon: ReactNode; children: ReactNode }) {
  return (
    <p className="mt-1 flex items-center gap-1.5 text-[0.85rem] font-medium text-muted-foreground [&_svg]:size-3.5 [&_svg]:shrink-0">
      {icon}
      {children}
    </p>
  );
}

export function StatusRow(props: { state: DotState; icon: ReactNode; title: string; text: ReactNode; action?: ReactNode; children?: ReactNode }) {
  return (
    <li className="px-3 py-2.5">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground [&_svg]:size-3.5">{props.icon}</span>
        <span className="flex min-w-48 flex-1 flex-col">
          <span className="flex items-center gap-1.5 text-xs font-medium">
            <StatusDot state={props.state} />
            {props.title}
          </span>
          <span className="text-[0.85rem] [overflow-wrap:anywhere] text-muted-foreground">{props.text}</span>
        </span>
        {props.action && <span className="ml-auto shrink-0">{props.action}</span>}
      </div>
      {props.children}
    </li>
  );
}

function CheckResults({ status }: { status: ReturnType<typeof useProfileStatus> }) {
  const { report, checking } = status;
  if (!report) return null;
  return (
    <motion.ul
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      className={cn("flex flex-col gap-1.5 rounded-lg bg-muted/40 px-3 py-2.5 transition-opacity", checking && "opacity-50")}
    >
      {report.checks.map((c) => (
        <li key={c.id} className="grid grid-cols-[0.9rem_8.5rem_1fr] items-start gap-2 text-xs max-sm:grid-cols-[0.9rem_1fr]">
          <StatusDot state={c.level} className="mt-1" />
          <span className="font-medium">{c.label}</span>
          <span className="selectable font-mono text-[0.81rem] break-words whitespace-pre-wrap text-muted-foreground max-sm:col-start-2">{c.message}</span>
        </li>
      ))}
    </motion.ul>
  );
}

function Details({ profile, authLines, testRepo }: { profile: ProfileView; authLines: string[]; testRepo?: string | null }) {
  const sshCommand = profile.sshKeyPath ? `\n[core]\n\tsshCommand = ssh -i ${profile.sshKeyPath} -o IdentitiesOnly=yes` : "";
  const file = `[user]\n\tname = ${profile.gitUserName}\n\temail = ${profile.gitUserEmail}${sshCommand}`;
  const linked = profile.linked ?? [];
  const rules = [profile.directory, ...linked].map((d) => `[includeIf "gitdir:${d}"]\n    path = ${profile.profileFile}\n`).join("");
  const block = `# >>> hanko >>>\n${rules}# <<< hanko <<<`;
  return (
    <Collapsible>
      <CollapsibleTrigger className="group flex items-center gap-1 text-[0.85rem] text-muted-foreground outline-none hover:text-foreground focus-visible:text-foreground">
        <ChevronRightIcon className="size-3.5 transition-transform group-data-panel-open:rotate-90" />
        Technische Details
      </CollapsibleTrigger>
      <CollapsibleContent className="h-(--collapsible-panel-height) overflow-hidden transition-[height] duration-200 ease-out data-ending-style:h-0 data-starting-style:h-0">
        <div className="flex flex-col gap-2 pt-2">
          <Muted>
            hanko schreibt die Identität nach <span className="font-mono">{profile.profileFile}</span>
            {profile.configFile && " (übernommen: der Rest der Datei bleibt unverändert)"} und bindet sie in ~/.gitconfig für diesen Ordner ein. Vor jeder
            Änderung entsteht eine Sicherung ~/.gitconfig.bak-….
          </Muted>
          {linked.length > 0 && (
            <Muted>
              Gilt auch für <span className="font-mono break-all">{linked.join(", ")}</span>. Aufheben mit hanko unlink.
            </Muted>
          )}
          <CodeBlock label={profile.profileFile}>{file}</CodeBlock>
          <CodeBlock label="~/.gitconfig">{block}</CodeBlock>
          {authLines.length > 0 && <CodeBlock label={`${forgeInfo[profile.forge ?? "gitlab"].cli} auth status`}>{authLines.join("\n")}</CodeBlock>}
          {testRepo && (
            <Muted>
              Geprüft in <span className="font-mono">{testRepo}</span>
            </Muted>
          )}
        </div>
      </CollapsibleContent>
    </Collapsible>
  );
}
