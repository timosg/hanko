// Guided setup for a new folder: where, who, which SSH key, which login. One button then
// saves the profile, creates the key, activates the folder and logs in, showing each step.
// SSH keys and glab/gh logins that exist already can be reused.
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { CheckIcon, CopyIcon, FolderOpenIcon, XIcon } from "lucide-react";
import { toast } from "sonner";
import { ErrorPanel, parseError } from "@/components/error-panel";
import { api, errorText, forgeInfo, type AuthStatus, type Forge, type ProfileView, type ReusableLogin, type SshKey } from "@/api";
import { StatusDot, type DotState } from "@/components/status-dot";
import { Muted } from "@/components/section";
import { PassphraseHint } from "@/components/passphrase-hint";
import { Choice, LoginChoices, loginKey, LoginsLoading } from "@/components/login-choices";
import { loginToast, TokenHelp, TokenInput } from "@/components/token-form";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { SheetHeader } from "@/ProfileDetail";
import { shortName } from "@/lib/names";
import { useKeyExists } from "@/lib/use-key-exists";
import { cn } from "@/lib/utils";

type KeyMode = "new" | "existing" | "none";
/** Select value for a key path typed by hand. */
const OTHER_KEY = "other";
type Progress = { label: string; state: DotState; detail?: string };

export function NewFolder(props: { defaultName?: string | null; globalKey?: string | null; profiles: ProfileView[]; onCreated: () => void; onAuth: (profileId: string, s: AuthStatus) => void; onOpen: (p: ProfileView) => void; onClose: () => void }) {
  const [dir, setDir] = useState("~/Documents/code/");
  const [name, setName] = useState("");
  const [nameTouched, setNameTouched] = useState(false);
  const [gitName, setGitName] = useState(props.defaultName ?? "");
  const [email, setEmail] = useState("");
  const [keys, setKeys] = useState<SshKey[] | null>(null);
  const [keyMode, setKeyMode] = useState<KeyMode>("new");
  const [pickedKey, setPickedKey] = useState("");
  const [otherKey, setOtherKey] = useState("");
  const [logins, setLogins] = useState<ReusableLogin[] | null>(null);
  /** `loginKey` of the login to reuse; "" for a new token. */
  const [reuse, setReuse] = useState("");
  const [forge, setForge] = useState<Forge | "none">("none");
  const [host, setHost] = useState("");
  const tokenRef = useRef<HTMLInputElement>(null);
  const [progress, setProgress] = useState<Progress[] | null>(null);
  const [result, setResult] = useState<{ profile: ProfileView; publicKey: string | null; ok: boolean } | null>(null);

  useEffect(() => {
    api
      .listSshKeys()
      .then(setKeys)
      .catch(() => setKeys([]));
    // Only an offer: without an answer, the token field is still there.
    api
      .reusableLogins()
      .then(setLogins)
      .catch(() => setLogins([]));
  }, []);

  const profileName = nameTouched ? name : shortName(dir);
  const newKeyPath = `~/.ssh/id_ed25519_${profileName || "<name>"}`;
  const newKeyExists = useKeyExists(profileName ? newKeyPath : null) === true;
  // Keys of other folders can lie outside ~/.ssh.
  const usedBy = (path: string) => props.profiles.filter((p) => p.sshKeyPath === path).map((p) => p.name);
  const knownKeys = [...new Set([...(keys ?? []).map((k) => k.path), ...props.profiles.flatMap((p) => p.sshKeyPath ?? []), ...(props.globalKey ? [props.globalKey] : [])])];
  const keyChoice = pickedKey || knownKeys[0] || OTHER_KEY;
  const existingKey = keyChoice === OTHER_KEY ? otherKey.trim() : keyChoice;
  const existingKeyFound = useKeyExists(keyMode === "existing" ? existingKey : null);
  const existingUsedBy = usedBy(existingKey);
  const forgeLogins = (logins ?? []).filter((l) => l.forge === forge);
  const reused = forgeLogins.find((l) => loginKey(l) === reuse && !l.expires);
  // An empty server field means github.com for GitHub (the backend fills it in too).
  const hostLabel = reused?.host || host.trim() || (forge === "github" ? forgeInfo.github.hostPlaceholder : "");
  const keyPath = keyMode === "new" ? newKeyPath : keyMode === "existing" ? existingKey : "";
  const running = progress !== null && result === null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    // Read the token once and clear the field right away; it only lives in this function.
    const token = tokenRef.current?.value.trim() ?? "";
    if (tokenRef.current) tokenRef.current.value = "";
    const login = forge !== "none" && (!!reused || !!token);

    // Ask again now: the check above may not have answered yet.
    const generateKey = keyMode === "new" && !(await api.sshKeyExists(newKeyPath).catch(() => newKeyExists));
    const steps: Progress[] = [
      { label: "Save folder", state: "skip" },
      ...(generateKey ? [{ label: "Create SSH key", state: "skip" as const }] : []),
      { label: "Activate folder", state: "skip" },
      ...(login ? [{ label: `Sign in to ${hostLabel}`, state: "skip" as const }] : []),
    ];
    setProgress(steps);
    let i = 0;
    const mark = (state: DotState, detail?: string) => {
      steps[i] = { ...steps[i], state, detail };
      setProgress([...steps]);
    };
    const step = async <T,>(fn: () => Promise<T>): Promise<T> => {
      mark("loading");
      try {
        const r = await fn();
        mark("ok");
        i++;
        return r;
      } catch (err) {
        mark("fail", errorText(err));
        throw err;
      }
    };

    let profile: ProfileView | null = null;
    let publicKey: string | null = null;
    try {
      profile = await step(() =>
        api.saveProfile({
          id: "",
          name: profileName,
          directory: dir,
          gitUserName: gitName,
          gitUserEmail: email,
          sshKeyPath: keyPath || undefined,
          forge: forge === "none" ? undefined : forge,
          forgeHost: forge === "none" ? undefined : reused?.host || host.trim() || undefined,
        }),
      );
      const p = profile;
      if (generateKey) publicKey = await step(() => api.generateSshKey(p.id));
      await step(() => api.applyGitConfig(p.id));
      if (login) {
        const res = await step(() => (reused ? api.authLoginFrom(p.id, reused.source) : api.authLogin(p.id, token)));
        props.onAuth(p.id, res.status);
        loginToast(p.forgeHost || hostLabel, res);
      }
      setResult({ profile: { ...p, applied: true }, publicKey, ok: true });
    } catch {
      // A failed first step leaves nothing behind: back to the form. Later failures keep
      // the saved profile; the rest can be finished in the folder.
      if (profile) setResult({ profile, publicKey, ok: false });
      else setProgress(null);
    }
    if (profile) props.onCreated();
  };

  return (
    <>
      <SheetHeader title={result ? (result.ok ? "Done" : "Almost done") : "New folder"} onClose={props.onClose} />
      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto max-w-2xl p-5">
          <AnimatePresence mode="wait" initial={false}>
            {progress ? (
              <motion.div key="run" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-5">
                <ul className="flex flex-col gap-2.5">
                  {progress.map((s) => (
                    <li key={s.label} className="flex flex-col gap-0.5">
                      <span className="flex items-center gap-2.5 text-sm">
                        {s.state === "loading" ? <Spinner className="size-3.5" /> : <StatusDot state={s.state} className="mx-[0.2rem]" />}
                        <span className={cn(s.state === "skip" && "text-muted-foreground")}>{s.label}</span>
                      </span>
                      {s.detail && <ErrorPanel className="ml-6" error={parseError(s.detail, `${s.label}: failed`)} />}
                    </li>
                  ))}
                </ul>
                {result && <Done result={result} onOpen={() => props.onOpen(result.profile)} onClose={props.onClose} />}
              </motion.div>
            ) : (
              <motion.form key="form" onSubmit={submit} initial={false} exit={{ opacity: 0, y: -4 }} className="flex flex-col gap-7">
                <Step n={1} title="Which folder?" text="Applies to every Git repo inside it, including new ones.">
                  <Field label="Path">
                    <div className="flex gap-1.5">
                      <Input className="h-8 min-w-0 flex-1 font-mono text-[0.85rem]" value={dir} onChange={(e) => setDir(e.target.value)} required autoFocus spellCheck={false} />
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() =>
                          api
                            .pickFolder(dir)
                            .then((d) => d && setDir(d))
                            .catch((e) => toast.error("Could not open the folder picker. Enter the path by hand.", { description: errorText(e) }))
                        }
                      >
                        <FolderOpenIcon /> Choose…
                      </Button>
                    </div>
                  </Field>
                  <Field label="Short name" hint="What hanko calls this folder.">
                    <Input
                      className="h-8 text-xs"
                      value={profileName}
                      onChange={(e) => {
                        setNameTouched(true);
                        setName(e.target.value);
                      }}
                      placeholder="client"
                      required
                    />
                  </Field>
                </Step>

                <Step n={2} title="Who are you there?" text="This is how you appear in the commits of these repos.">
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <Field label="Name">
                      <Input className="h-8 text-xs" value={gitName} onChange={(e) => setGitName(e.target.value)} placeholder="First Last" required />
                    </Field>
                    <Field label="Email">
                      <Input className="h-8 text-xs" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@work.example" required />
                    </Field>
                  </div>
                </Step>

                <Step n={3} title="SSH key" text="So push and pull use the right key in this folder.">
                  <div role="radiogroup" aria-label="SSH key" className="flex flex-col gap-1.5">
                    <Choice checked={keyMode === "new"} onSelect={() => setKeyMode("new")} title="Create a new key" badge="recommended">
                      <span className="font-mono">{newKeyPath}</span>
                      {newKeyExists && " already exists and will be used."}
                    </Choice>
                    <Choice
                      checked={keyMode === "existing"}
                      onSelect={() => setKeyMode("existing")}
                      title="Use an existing key"
                    >
                      For example from another folder or from ~/.ssh.
                    </Choice>
                    {keyMode === "existing" && keys && (
                      <div className="ml-7 flex flex-col gap-1.5">
                        <Select
                          items={[...knownKeys.map((k) => ({ value: k, label: k })), { value: OTHER_KEY, label: "Another path…" }]}
                          value={keyChoice}
                          onValueChange={(v) => setPickedKey(String(v))}
                        >
                          <SelectTrigger aria-label="Key" className="h-8 w-full font-mono text-[0.85rem]">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {knownKeys.map((k) => {
                              const about = [keys.find((x) => x.path === k)?.comment, usedBy(k).length > 0 && `used in ${usedBy(k).join(", ")}`].filter(Boolean).join(" · ");
                              return (
                                <SelectItem key={k} value={k} className="text-[0.85rem]">
                                  <span className="font-mono">{k}</span>
                                  {about && <span className="text-muted-foreground">{about}</span>}
                                </SelectItem>
                              );
                            })}
                            <SelectItem value={OTHER_KEY} className="text-[0.85rem]">
                              Another path…
                            </SelectItem>
                          </SelectContent>
                        </Select>
                        {keyChoice === OTHER_KEY && (
                          <Input
                            aria-label="Path to the private key"
                            className="h-8 font-mono text-[0.85rem]"
                            value={otherKey}
                            onChange={(e) => setOtherKey(e.target.value)}
                            placeholder="~/keys/id_ed25519"
                            required
                            spellCheck={false}
                            autoComplete="off"
                          />
                        )}
                        {existingKeyFound === false && <Muted className="text-amber-700 dark:text-amber-400">There is no key file at this path.</Muted>}
                        {existingUsedBy.length > 0 && (
                          <Muted>
                            Also used in {existingUsedBy.join(", ")}. On a Git server, a key belongs to exactly one account, so another account on the same server needs
                            its own key.
                          </Muted>
                        )}
                      </div>
                    )}
                    <Choice checked={keyMode === "none"} onSelect={() => setKeyMode("none")} title="No key of its own">
                      Your normal SSH settings apply.
                    </Choice>
                  </div>
                </Step>

                <Step n={4} title="Sign-in for glab or gh" text="Optional. Needed for commands such as glab mr create or gh pr create. The sign-in applies only in this folder.">
                  <div role="radiogroup" aria-label="Platform" className="flex flex-wrap gap-1.5">
                    {(["none", "gitlab", "github"] as const).map((f) => (
                      <button
                        key={f}
                        type="button"
                        role="radio"
                        aria-checked={forge === f}
                        onClick={() => {
                          setForge(f);
                          setHost(f === "github" ? "github.com" : "");
                          setReuse("");
                        }}
                        className={cn(
                          "h-8 rounded-md border px-3 text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/50 pointer-coarse:h-10",
                          forge === f ? "border-foreground/40 bg-muted font-medium" : "text-muted-foreground hover:text-foreground",
                        )}
                      >
                        {f === "none" ? "Later" : `${forgeInfo[f].label} (${forgeInfo[f].cli})`}
                      </button>
                    ))}
                  </div>
                  {forge !== "none" && (
                    <motion.div initial={{ opacity: 0, y: -4 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-3">
                      {logins === null && <LoginsLoading />}
                      {forgeLogins.length > 0 && (
                        <LoginChoices logins={forgeLogins} selected={reused} onSelect={(l) => setReuse(l ? loginKey(l) : "")} />
                      )}
                      {!reused && (
                        <>
                          <Field label="Server">
                            <Input
                              className="h-8 font-mono text-[0.85rem]"
                              value={host}
                              onChange={(e) => setHost(e.target.value)}
                              placeholder={forgeInfo[forge].hostPlaceholder}
                              required
                              spellCheck={false}
                            />
                          </Field>
                          <Field label="Token" hint={host.trim() ? undefined : "Leave empty to sign in later."}>
                            <TokenInput ref={tokenRef} forge={forge} />
                          </Field>
                          {host.trim() && <TokenHelp forge={forge} host={host.trim()} />}
                        </>
                      )}
                    </motion.div>
                  )}
                </Step>

                <div className="flex justify-end gap-1.5 border-t pt-4">
                  <Button type="button" variant="ghost" onClick={props.onClose}>
                    Cancel
                  </Button>
                  <Button type="submit" disabled={running}>
                    Set up
                  </Button>
                </div>
              </motion.form>
            )}
          </AnimatePresence>
        </div>
      </ScrollArea>
    </>
  );
}

function Done(props: { result: { profile: ProfileView; publicKey: string | null; ok: boolean }; onOpen: () => void; onClose: () => void }) {
  const { profile, publicKey, ok } = props.result;
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(publicKey ?? "");
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Fall back to the backend, which uses pbcopy.
      await api.copyPublicKey(profile.id).then(() => setCopied(true), (e) => toast.error("Could not copy", { description: errorText(e) }));
    }
  };
  return (
    <motion.div initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-4 border-t pt-4">
      <p className="text-sm">
        {ok ? (
          <>
            Commits in <span className="font-mono text-[0.85rem]">{profile.directory}</span> now use{" "}
            <span className="font-medium">{profile.gitUserEmail}</span>.
          </>
        ) : (
          "The folder is saved, but one step failed. You can finish it in the folder."
        )}
      </p>
      {publicKey && (
        <div className="flex flex-col gap-2 rounded-xl border bg-card p-4">
          <p className="text-xs font-medium">One more step: add the new key</p>
          <Muted>
            {profile.forge && profile.forgeHost
              ? `Paste it on ${profile.forgeHost} under Settings → SSH Keys.`
              : "Paste it on your Git server under Settings → SSH Keys."}
          </Muted>
          <code className="selectable rounded bg-muted px-2 py-1.5 font-mono text-[0.77rem] break-all">{publicKey}</code>
          <Button size="sm" variant="outline" className="w-fit" onClick={copy}>
            {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
            {copied ? "Copied" : "Copy public key"}
          </Button>
          {profile.sshKeyPath && <PassphraseHint keyPath={profile.sshKeyPath} />}
        </div>
      )}
      <div className="flex justify-end gap-1.5">
        <Button variant="ghost" onClick={props.onClose}>
          <XIcon /> Close
        </Button>
        <Button onClick={props.onOpen}>Open folder</Button>
      </div>
    </motion.div>
  );
}

function Step(props: { n: number; title: string; text: string; children: ReactNode }) {
  return (
    <section className="grid grid-cols-[1.75rem_1fr] gap-x-2 gap-y-3">
      <span className="flex size-6 -rotate-6 items-center justify-center rounded-[0.35rem] bg-seal font-serif text-[0.85rem] font-semibold text-white tabular-nums">
        {props.n}
      </span>
      <div className="flex flex-col gap-0.5">
        <h2 className="font-serif text-[1.1rem] leading-tight font-semibold">{props.title}</h2>
        <Muted>{props.text}</Muted>
      </div>
      <div className="col-start-2 flex flex-col gap-3">{props.children}</div>
    </section>
  );
}

function Field(props: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {/* The label wraps its control, so clicking it focuses the field and screen readers announce it. */}
      <label className="flex flex-col gap-1">
        <span className="text-[0.85rem] font-medium text-muted-foreground">{props.label}</span>
        {props.children}
      </label>
      {props.hint && <span className="text-[0.77rem] text-muted-foreground/80">{props.hint}</span>}
    </div>
  );
}
