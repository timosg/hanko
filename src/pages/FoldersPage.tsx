// Home screen: one card per folder, sealed when its Git identity is live. Each card shows who
// commits there (Git, SSH key) and the folder's own glab/gh login. Folders set up by hand in
// ~/.gitconfig look the same. Below: everything outside these folders, i.e. the standard
// identity and logins still left in glab/gh's global config.
import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { motion } from "motion/react";
import { PencilIcon, PlusIcon } from "lucide-react";
import { toast } from "sonner";
import { api, forgeInfo, type AuthStatus, type Forge, type GitOverview, type ProfileView, type Rule } from "@/api";
import { ConfirmButton } from "@/components/confirm-button";
import { UpdateBanner } from "@/components/update-banner";
import { WrapperBanner } from "@/components/wrapper-setup";
import { RefreshButton } from "@/components/page-heading";
import { Seal } from "@/components/seal";
import { StatusDot, type DotState } from "@/components/status-dot";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { quickStatus, type AppData, type FolderAuth } from "@/lib/app-data";
import { useAction } from "@/lib/use-action";
import { cn } from "@/lib/utils";

// The entrance stagger plays once per app start, not on every return to this page.
let introPlayed = false;

/** The whole card opens through the stretched title button; other buttons need `relative z-10`. */
const cardCls =
  "relative flex flex-col gap-5 rounded-2xl border bg-card p-5 shadow-[0_1px_2px_rgb(60_40_20/0.06)] transition-[box-shadow,translate] duration-150 has-[[data-card-open]:hover]:-translate-y-0.5 has-[[data-card-open]:hover]:shadow-[0_6px_18px_-6px_rgb(60_40_20/0.18)] has-[[data-card-open]:focus-visible]:ring-2 has-[[data-card-open]:focus-visible]:ring-ring";

export function FoldersPage(props: {
  data: AppData;
  onOpen: (id: string, login?: boolean) => void;
  onNew: () => void;
  onOpenFound: (condition: string) => void;
  onRefresh: () => Promise<void>;
}) {
  const { profiles, overview, auth, globals, globalHosts, wrapper } = props.data;
  const found = overview?.rules.filter((r) => r.adoptable) ?? [];
  // Decided once per mount: if a later render dropped `animate`, motion would send the cards
  // back to their initial (invisible) state mid-entrance.
  const [intro] = useState(() => {
    const first = !introPlayed;
    introPlayed = true;
    return first;
  });
  const enter = (i: number) =>
    intro ? { initial: { opacity: 0, y: 6 }, animate: { opacity: 1, y: 0, transition: { delay: i * 0.035 } } } : { initial: false as const };

  const missing = globals?.filter((fa) => !fa.installed).map((fa) => fa.forge) ?? [];
  const wrapperActive = !!wrapper && wrapper.installed && wrapper.shell;
  const n = profiles.length + found.length;

  return (
    <div className="flex flex-col gap-8">
      <header className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
        <div className="flex min-w-0 flex-1 basis-80 flex-col gap-1.5">
          <h1 className="font-serif text-[2.1rem] leading-none font-semibold tracking-tight text-balance">Git identity per folder</h1>
          <p className="text-[0.95rem] text-muted-foreground text-pretty">
            {n === 0
              ? "Name, email, SSH key and glab/gh sign-in, depending on the folder you work in."
              : `${n} ${n === 1 ? "folder" : "folders"} with ${n === 1 ? "its" : "their"} own rule in ~/.gitconfig${found.length ? `, ${found.length} set up by you` : ""}.`}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <RefreshButton onRefresh={props.onRefresh} busy={props.data.refreshing} label="Check everything again" />
          <Button onClick={props.onNew}>
            <PlusIcon /> New folder
          </Button>
        </div>
      </header>

      {props.data.update && <UpdateBanner update={props.data.update} />}
      {wrapper && !wrapperActive && <WrapperBanner status={wrapper} onChange={props.data.setWrapper} />}

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
        {profiles.map((p, i) => (
          <motion.div key={p.id} {...enter(i)} className="grid">
            <FolderCard p={p} auth={auth} missing={missing} onOpen={(login) => props.onOpen(p.id, login)} />
          </motion.div>
        ))}
        {found.map((r, i) => (
          <motion.div key={r.condition} {...enter(profiles.length + i)} className="grid">
            <FoundCard rule={r} onOpen={() => props.onOpenFound(r.condition)} />
          </motion.div>
        ))}
        {n % 2 === 0 && (
          <motion.button
            {...enter(n)}
            onClick={props.onNew}
            className="flex min-h-24 items-center justify-center gap-2 rounded-2xl border border-dashed text-[0.88rem] text-muted-foreground outline-none transition-colors hover:border-seal/50 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring sm:col-span-2 [&_svg]:size-4"
          >
            <PlusIcon /> {n === 0 ? "Set up your first folder" : "New folder"}
          </motion.button>
        )}
        {n % 2 === 1 && (
          <motion.button
            {...enter(n)}
            onClick={props.onNew}
            className="flex min-h-40 flex-col items-center justify-center gap-3 rounded-2xl border border-dashed text-[0.88rem] text-muted-foreground outline-none transition-colors hover:border-seal/50 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
          >
            <Seal name="+" live={false} />
            New folder
          </motion.button>
        )}
      </div>

      {overview && (
        <motion.div {...enter(n + 1)}>
          <Elsewhere
            overview={overview}
            globals={globals ? globalHosts : null}
            unchecked={globals?.filter((fa) => fa.error).map((fa) => fa.cli) ?? []}
            wrapperActive={wrapperActive}
            onSaved={props.data.reloadOverview}
            onGlobalsChanged={props.data.reloadGlobals}
          />
        </motion.div>
      )}
    </div>
  );
}

/* ---------- building blocks ---------- */

function splitDir(dir: string) {
  const parts = dir.replace(/\/+$/, "").split("/");
  const leaf = parts.pop() ?? dir;
  return { leaf, parent: parts.length ? parts.join("/") + "/" : "" };
}

function Path({ dir }: { dir: string }) {
  const { leaf, parent } = splitDir(dir);
  return (
    // Long paths lose their start, never the folder name: ellipsis on the left.
    <span className="block truncate text-left font-mono text-[0.75rem] text-muted-foreground [direction:rtl]" title={dir}>
      <bdi>
        {parent}
        <span className="text-foreground/80">{leaf}/</span>
      </bdi>
    </span>
  );
}

/** Seal, name and path as the stretched button that opens the card. */
function CardTitle({ name, live, dir, onClick, badge }: { name: string; live: boolean; dir: string; onClick: () => void; badge?: ReactNode }) {
  return (
    <button data-card-open onClick={onClick} className="flex min-w-0 items-start gap-4 text-left outline-none after:absolute after:inset-0 after:rounded-2xl">
      <Seal name={name} live={live} />
      <span className="flex min-w-0 flex-1 flex-col gap-1 pt-0.5">
        <span className="flex min-w-0 items-baseline gap-2">
          <span className="truncate font-serif text-[1.3rem] leading-tight font-semibold">{name}</span>
          {badge}
        </span>
        <Path dir={dir} />
      </span>
    </button>
  );
}

/** Who commits here: the name large, the e-mail below. */
function Who({ name, email, children }: { name?: string | null; email?: string | null; children?: ReactNode }) {
  if (!name && !email) return <p className="text-[0.88rem] text-muted-foreground text-pretty">{children}</p>;
  return (
    <p className="flex min-w-0 flex-col gap-0.5">
      <span className="truncate text-[0.98rem] font-medium">{name}</span>
      <span className="truncate text-[0.85rem] text-muted-foreground">{email}</span>
    </p>
  );
}

/** The card's small print under a dashed rule: SSH key and the CLI login. */
function Facts({ children }: { children: ReactNode }) {
  return <div className="mt-auto flex flex-col gap-1 border-t border-dashed pt-3">{children}</div>;
}

/** One fact with its status light. */
function Line({ state, children, mono, action }: { state?: DotState; children: ReactNode; mono?: boolean; action?: ReactNode }) {
  return (
    <span className="flex min-h-6 min-w-0 items-center gap-2 text-[0.82rem]">
      {state ? <StatusDot state={state} className="size-1.5 shrink-0" /> : <span className="size-1.5 shrink-0" />}
      <span className={cn("min-w-0 truncate", mono && "font-mono text-[0.77rem]")}>{children}</span>
      {action && <span className="relative z-10 ml-auto shrink-0">{action}</span>}
    </span>
  );
}

const Dim = ({ children }: { children: ReactNode }) => <span className="text-muted-foreground">{children}</span>;

/* ---------- cards ---------- */

function FolderCard({ p, auth, missing, onOpen }: { p: ProfileView; auth: FolderAuth; missing: Forge[]; onOpen: (login?: boolean) => void }) {
  const s = quickStatus(p, auth);
  const cli = p.forge ? forgeInfo[p.forge].cli : null;
  return (
    <div className={cardCls}>
      <CardTitle name={p.name} live={p.applied} dir={p.directory} onClick={() => onOpen()} />
      {p.applied ? (
        <Who name={p.gitUserName} email={p.gitUserEmail} />
      ) : (
        <Who>
          <StatusDot state="warn" className="mr-2 size-1.5 align-middle" />
          Not active yet: commits use your default identity
        </Who>
      )}
      <Facts>
        <Line state={s.ssh} mono={!!p.sshKeyPath}>
          {p.sshKeyPath ?? <Dim>No SSH key of its own</Dim>}
        </Line>
        {!p.forge || !cli ? (
          <Line state="skip">
            <Dim>No sign-in set up</Dim>
          </Line>
        ) : missing.includes(p.forge) ? (
          <Line state="warn">
            <Dim>
              {cli} is missing: <code className="selectable font-mono">brew install {cli}</code>
            </Dim>
          </Line>
        ) : (
          <Line
            state={s.auth}
            action={
              s.auth === "fail" && (
                <Button size="xs" variant="outline" onClick={() => onOpen(true)}>
                  Sign in
                </Button>
              )
            }
          >
            {cli} ·{" "}
            {s.auth === "loading" ? <Dim>checking…</Dim> : s.user ? <>signed in as {s.user}</> : <Dim>not signed in to {p.forgeHost}</Dim>}
          </Line>
        )}
      </Facts>
    </div>
  );
}

/** A folder set up by hand in ~/.gitconfig: same card, marked "set up by you". */
function FoundCard({ rule, onOpen }: { rule: Rule; onOpen: () => void }) {
  const { leaf } = splitDir(rule.directory ?? "");
  const id = rule.identity;
  return (
    <div className={cardCls}>
      <CardTitle
        name={leaf}
        live={!rule.overriddenBy}
        dir={rule.directory ?? ""}
        onClick={onOpen}
        badge={
          <span className="shrink-0 text-[0.75rem] text-muted-foreground italic" title={`Set up in ${rule.file}`}>
            set up by you
          </span>
        }
      />
      <Who name={id?.name} email={id?.email} />
      <Facts>
        {rule.overriddenBy && <Line state="warn">Not in effect right now: Git uses {rule.overriddenBy}</Line>}
        <Line state={id?.sshKey ? "ok" : "skip"} mono={!!id?.sshKey}>
          {id?.sshKey ?? <Dim>No SSH key of its own</Dim>}
        </Line>
        <Line state="skip">
          <Dim>No sign-in yet: edit the folder to set one up</Dim>
        </Line>
      </Facts>
    </div>
  );
}

/** "Everywhere else": the global identity (edited in place) and leftover global glab/gh logins. */
function Elsewhere({
  overview,
  globals,
  unchecked,
  wrapperActive,
  onSaved,
  onGlobalsChanged,
}: {
  overview: GitOverview;
  globals: AuthStatus[] | null;
  /** CLIs whose logins could not be read: not the same as "no login". */
  unchecked: string[];
  wrapperActive: boolean;
  onSaved: () => Promise<void>;
  onGlobalsChanged: () => Promise<void>;
}) {
  const g = overview.global;
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(g.name ?? "");
  const [email, setEmail] = useState(g.email ?? "");
  const { busy, run } = useAction();
  useEffect(() => {
    if (editing) return;
    setName(g.name ?? "");
    setEmail(g.email ?? "");
  }, [g.name, g.email, editing]);
  const current = [g.name, g.email].filter(Boolean).join(" · ");

  const save = async (e: FormEvent) => {
    e.preventDefault();
    const res = await run(() => api.setGlobalIdentity(name, email), "Could not save");
    if (res !== undefined) {
      toast.success("Saved", { description: res ? `Backup: ${res}` : undefined });
      await onSaved();
      setEditing(false);
    }
  };

  return (
    <section aria-labelledby="elsewhere" className="flex flex-col gap-4 rounded-2xl border border-dashed p-5">
      <div className="flex flex-col gap-0.5">
        <h2 id="elsewhere" className="font-serif text-[1.15rem] font-semibold">
          Everywhere else
        </h2>
        <p className="text-[0.85rem] text-muted-foreground">Applies wherever no folder above says otherwise.</p>
      </div>
      <div className="grid gap-x-6 gap-y-4 sm:grid-cols-2">
        <Labeled label="Default identity">
          {editing ? (
            <form onSubmit={save} className="flex flex-col gap-1.5">
              <Input aria-label="Name" className="h-8 text-[0.85rem]" value={name} onChange={(e) => setName(e.target.value)} placeholder="Name" autoFocus />
              <Input aria-label="Email" className="h-8 text-[0.85rem]" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="Email" />
              <span className="flex justify-end gap-1">
                <Button type="button" size="xs" variant="ghost" onClick={() => setEditing(false)}>
                  Cancel
                </Button>
                <Button type="submit" size="xs" disabled={busy}>
                  {busy && <Spinner />} Save
                </Button>
              </span>
            </form>
          ) : (
            <Line
              state={current ? "ok" : "warn"}
              action={
                <Button size="xs" variant="ghost" onClick={() => setEditing(true)}>
                  <PencilIcon /> Change
                </Button>
              }
            >
              {current || <Dim>None: Git asks at your first commit</Dim>}
            </Line>
          )}
        </Labeled>
        <Labeled label="glab and gh outside your folders">
          {globals === null ? (
            <Line state="loading">
              <Dim>checking…</Dim>
            </Line>
          ) : globals.length === 0 && unchecked.length === 0 ? (
            <Line state={wrapperActive ? "ok" : "warn"}>{wrapperActive ? "Not signed in" : <Dim>No global sign-in</Dim>}</Line>
          ) : (
            <>
              {globals.map((h) => (
                <GlobalLogin key={`${h.forge}:${h.host}`} h={h} onDone={onGlobalsChanged} />
              ))}
              {unchecked.map((cli) => (
                <Line key={cli} state="warn">
                  {cli} <Dim>could not be checked, so it may still be signed in</Dim>
                </Line>
              ))}
            </>
          )}
        </Labeled>
      </div>
    </section>
  );
}

function Labeled({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <span className="text-[0.78rem] text-muted-foreground">{label}</span>
      {children}
    </div>
  );
}

/** A login left in glab/gh's global config: applies wherever no folder says otherwise. */
function GlobalLogin({ h, onDone }: { h: AuthStatus; onDone: () => Promise<void> }) {
  const { busy, run } = useAction();
  const cli = forgeInfo[h.forge].cli;
  const logout = async () => {
    const ok = await run(() => api.globalLogout(h.forge, h.host).then(() => true), "Could not remove the sign-in");
    if (ok) {
      toast.success(`Global ${cli} sign-in to ${h.host} removed`);
      await onDone();
    }
  };
  return (
    <Line
      state="warn"
      action={
        <ConfirmButton
          title={`Remove the global ${cli} sign-in to ${h.host}?`}
          description={`This removes the sign-in${h.user ? ` of ${h.user}` : ""} from the global ${cli} configuration and its token from the macOS keychain. If a folder uses the same token, it keeps it. Folders with their own sign-in are not affected.`}
          confirmLabel="Remove"
          destructive
          variant="ghost"
          size="xs"
          disabled={busy}
          onConfirm={logout}
        >
          Remove
        </ConfirmButton>
      }
    >
      {cli} · {h.host} <Dim>{h.user ? `global as ${h.user}` : "global"}</Dim>
    </Line>
  );
}
