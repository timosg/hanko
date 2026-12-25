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
        <Button size="icon-sm" variant="ghost" aria-label="Close" onClick={onClose}>
          <XIcon />
        </Button>
      </div>
    </header>
  );
}

export function ProfileDetail(props: {
  profile: ProfileView;
  /** Open with the login form showing (the card's "Sign in"). */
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
      toast.success(`“${profile.name}” removed from hanko`, {
        description: res.restored ? `The folder uses your own rule with ${profile.configFile} again, as before hanko.` : undefined,
      });
      if (res.warning) toast.warning(res.warning);
      props.onDeleted();
    } catch (e) {
      toast.error("Could not remove the folder", { description: errorText(e) });
    }
  };

  const activate = async () => {
    const res = await run(() => api.applyGitConfig(profile.id), "Could not activate the folder");
    if (res) {
      toast.success("Folder is active", { description: res.backup ? `Backup: ${res.backup}` : undefined });
      props.onChanged();
    }
  };

  const generate = async () => {
    const key = await run(() => api.generateSshKey(profile.id), "Could not create the key");
    if (key) {
      setPublicKey(key);
      setFreshKey(true);
      toast.success("Key created", { description: profile.sshKeyPath });
      status.refreshKey();
    }
  };

  const copy = async () => {
    const key = await run(() => api.copyPublicKey(profile.id), "Could not copy");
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
    const s = await run(() => api.authLogout(profile.id), "Could not sign out");
    if (s) {
      toast.success(`Signed out of ${cli} in “${profile.name}”`);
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
          title={`Remove “${profile.name}” from hanko?`}
          description={
            <>
              {profile.configFile && profile.applied
                ? `The folder then works as it did before hanko: the rule for ${profile.directory} goes back to your part of ~/.gitconfig and still uses ${profile.configFile}.`
                : `Repos in ${profile.directory} then use your default identity again.`}{" "}
              {!!profile.linked?.length && `${profile.linked.join(", ")} will also lose the identity and sign-in of this folder. `}
              {cli
                ? `The SSH key stays. The folder is signed out of ${cli}. A token that another folder still uses stays in the keychain.`
                : "The SSH key stays."}
            </>
          }
          confirmLabel="Remove"
          destructive
          size="icon-sm"
          className="text-muted-foreground hover:text-destructive"
          onConfirm={remove}
        >
          <Trash2Icon />
          <span className="sr-only">Remove</span>
        </ConfirmButton>
      </SheetHeader>

      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto flex max-w-2xl flex-col gap-7 p-5">
          <Section
            title="Status"
            actions={
              <Button size="sm" variant="outline" onClick={status.runChecks} disabled={status.checking}>
                {status.checking ? <Spinner /> : <ShieldCheckIcon />}
                {status.report ? "Check again" : "Check everything"}
              </Button>
            }
          >
            <Scope icon={<FolderIcon />}>Only for this folder</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={profile.applied ? "ok" : "warn"}
                icon={<FolderGit2Icon />}
                title={profile.applied ? "Active" : "Not active yet"}
                text={
                  profile.applied ? (
                    <>
                      Commits use {profile.gitUserName} · <span className="text-foreground">{profile.gitUserEmail}</span>
                    </>
                  ) : (
                    "Commits in this folder still use your default identity."
                  )
                }
                action={
                  !profile.applied && (
                    <Button size="sm" onClick={activate} disabled={busy}>
                      {busy && <Spinner />} Activate
                    </Button>
                  )
                }
              />
              <StatusRow
                state={sshState}
                icon={<KeyRoundIcon />}
                title={!profile.sshKeyPath ? "No SSH key of its own" : status.keyExists === false ? "SSH key is missing" : "SSH key"}
                text={!profile.sshKeyPath ? "Your normal SSH settings apply." : <span className="font-mono">{profile.sshKeyPath}</span>}
                action={
                  status.keyExists === false ? (
                    <Button size="sm" onClick={generate} disabled={busy}>
                      Create
                    </Button>
                  ) : status.keyExists ? (
                    <Button size="sm" variant="outline" onClick={copy} disabled={busy}>
                      {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
                      {copied ? "Copied" : "Copy public key"}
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
                          Paste it on {profile.forgeHost ?? "your Git server"} under Settings → SSH Keys.
                        </Muted>
                        {freshKey && profile.sshKeyPath && <PassphraseHint keyPath={profile.sshKeyPath} />}
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </StatusRow>
            </ul>

            <Scope icon={<ServerIcon />}>glab/gh sign-in · only in this folder</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={authState}
                icon={<LogInIcon />}
                title={!cli ? "No sign-in" : authFailed ? `${cli}: status unknown` : status.auth?.authenticated ? `${cli}: signed in` : `${cli}: not signed in`}
                text={
                  !cli ? (
                    "Choose GitLab or GitHub as the sign-in below under Settings."
                  ) : authFailed ? (
                    <>
                      Could not check {profile.forgeHost}: <span className="text-foreground">{status.authError}</span>
                    </>
                  ) : status.auth?.authenticated ? (
                    <>
                      as <span className="text-foreground">{status.auth.user ?? "?"}</span> on {profile.forgeHost}
                    </>
                  ) : (
                    <>on {profile.forgeHost}</>
                  )
                }
                action={
                  cli &&
                  !loggingIn &&
                  (authFailed ? (
                    <div className="flex gap-1.5">
                      <Button size="sm" variant="outline" onClick={status.refreshAuth}>
                        Check again
                      </Button>
                      <Button size="sm" onClick={() => setLoggingIn(true)}>
                        Sign in
                      </Button>
                    </div>
                  ) : !status.auth ? null : status.auth.authenticated ? (
                    <div className="flex flex-wrap gap-1.5">
                      <Button size="sm" variant="outline" onClick={() => setLoggingIn(true)} disabled={busy}>
                        Switch account
                      </Button>
                      <ConfirmButton
                        title={`Sign out of ${cli} in “${profile.name}”?`}
                        description={
                          shared.length > 0
                            ? `${cli} will no longer be signed in in this folder. The token stays in the keychain as long as another folder on the same server (${shared.map((p) => p.name).join(", ")}) is signed in.`
                            : `${cli} will no longer be signed in in this folder. ${profile.forge === "github" ? "The folder’s token" : "The token"} is removed from the macOS keychain.`
                        }
                        confirmLabel="Sign out"
                        variant="outline"
                        disabled={busy}
                        onConfirm={logout}
                      >
                        Sign out
                      </ConfirmButton>
                    </div>
                  ) : (
                    <Button size="sm" onClick={() => setLoggingIn(true)}>
                      Sign in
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
                            Switches only the account for {cli}. The name, email and SSH key of the folder stay.
                            {shared.length > 0 &&
                              ` ${cli} allows only one account per server. To use a different one, first sign out of the other folders on this server (${shared.map((p) => p.name).join(", ")}).`}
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
                            `This removes your global sign-in to ${profile.forgeHost}${globalLogin.user ? ` (${globalLogin.user})` : ""}, so that ${cli} is signed in only here.`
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
                  {cli} uses one account per server for all folders. Folders on the same server ({shared.map((p) => p.name).join(", ")}) therefore use the same
                  GitLab account, even though you sign in to each folder separately.
                </li>
              )}
            </ul>
            <CheckResults status={status} />
          </Section>

          <Section title="Settings">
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
  // As in the file: git needs the path quoted only with unusual characters.
  const path = /[ ()&',]/.test(profile.profileFile) ? `"${profile.profileFile}"` : profile.profileFile;
  const rules = [profile.directory, ...linked].map((d) => `[includeIf "gitdir:${d}"]\n    path = ${path}\n`).join("");
  const block = `# >>> hanko >>>\n${rules}# <<< hanko <<<`;
  return (
    <Collapsible>
      <CollapsibleTrigger className="group flex items-center gap-1 text-[0.85rem] text-muted-foreground outline-none hover:text-foreground focus-visible:text-foreground">
        <ChevronRightIcon className="size-3.5 transition-transform group-data-panel-open:rotate-90" />
        Technical details
      </CollapsibleTrigger>
      <CollapsibleContent className="h-(--collapsible-panel-height) overflow-hidden transition-[height] duration-200 ease-out data-ending-style:h-0 data-starting-style:h-0">
        <div className="flex flex-col gap-2 pt-2">
          <Muted>
            hanko writes the identity to <span className="font-mono">{profile.profileFile}</span>
            {profile.configFile && " (adopted: the rest of the file stays unchanged)"} and includes it in ~/.gitconfig for this folder. Before every change, it
            makes a backup ~/.gitconfig.bak-….
          </Muted>
          {linked.length > 0 && (
            <Muted>
              Also applies to <span className="font-mono break-all">{linked.join(", ")}</span>. To undo, use hanko unlink.
            </Muted>
          )}
          <CodeBlock label={profile.profileFile}>{file}</CodeBlock>
          <CodeBlock label="~/.gitconfig">{block}</CodeBlock>
          {authLines.length > 0 && <CodeBlock label={`${forgeInfo[profile.forge ?? "gitlab"].cli} auth status`}>{authLines.join("\n")}</CodeBlock>}
          {testRepo && (
            <Muted>
              Checked in <span className="font-mono">{testRepo}</span>
            </Muted>
          )}
        </div>
      </CollapsibleContent>
    </Collapsible>
  );
}
