// Token input for glab/gh. The token lives only in the DOM input until it is sent, then the
// input is cleared at once: never in React state, never stored, never logged.
import { forwardRef, useRef, useState, type FormEvent, type ReactNode } from "react";
import { AnimatePresence } from "motion/react";
import { ArrowUpRightIcon } from "lucide-react";
import { toast } from "sonner";
import { api, errorText, forgeInfo, type AuthStatus, type Forge, type FolderLogin } from "@/api";
import { ErrorPanel, parseError, type ParsedError } from "@/components/error-panel";
import { Muted } from "@/components/section";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { useAction } from "@/lib/use-action";

/** Bare password field for a token; the parent reads and clears it. */
export const TokenInput = forwardRef<HTMLInputElement, { forge: Forge; id?: string; autoFocus?: boolean }>(function TokenInput(props, ref) {
  return (
    <Input
      ref={ref}
      id={props.id}
      type="password"
      placeholder={forgeInfo[props.forge].tokenHint}
      autoComplete="off"
      spellCheck={false}
      autoFocus={props.autoFocus}
      name="forge-token"
      className="h-8 min-w-48 flex-1 font-mono text-[0.85rem]"
    />
  );
});

/** Where to get a token and which rights it needs. */
export function TokenHelp({ forge, host }: { forge: Forge; host: string }) {
  const info = forgeInfo[forge];
  const { run } = useAction();
  return (
    <Muted>
      <button
        type="button"
        className="inline-flex items-center gap-0.5 font-medium text-foreground underline-offset-2 hover:underline"
        onClick={() => run(() => api.openTokenPage(forge, host))}
      >
        Create a token on {host} <ArrowUpRightIcon className="size-3" />
      </button>{" "}
      {forge === "gitlab" ? (
        <>
          (legacy token, scopes: {info.scopes.join(", ")}). It goes straight to {info.cli} and into the macOS keychain. hanko does not store it. The sign-in applies only in this folder.
        </>
      ) : (
        <>
          (scopes: {info.scopes.join(", ")}; a fine-grained token for an organization works too). It gets its own entry in the macOS keychain, only for this
          folder. So every folder can have its own token, for example one per organization.
        </>
      )}
    </Muted>
  );
}

/** Toast after a folder login, naming global logins that were removed on the way. */
export function loginToast(host: string, res: FolderLogin) {
  toast.success(`Signed in to ${host}${res.status.user ? ` as ${res.status.user}` : ""}`, {
    description: res.removedGlobal.length
      ? `Applies only in this folder. The global sign-in (${res.removedGlobal.join(", ")}) was removed.`
      : "Applies only in this folder.",
  });
  if (res.warning) toast.warning(res.warning);
}

/** Token field plus "Sign in" for one folder; reports the new status. */
export function TokenForm(props: {
  profileId: string;
  forge: Forge;
  host: string;
  /** Shown above the help text, e.g. that a global login will be removed. */
  note?: ReactNode;
  onLoggedIn: (s: AuthStatus) => void;
  onCancel?: () => void;
  /** A login is running. It cannot be stopped, so nothing else may start or close the form. */
  onBusyChange?: (busy: boolean) => void;
  autoFocus?: boolean;
}) {
  const ref = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  // Shown in place (not as a toast) so it stays while the user fixes the token.
  const [error, setError] = useState<ParsedError | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const input = ref.current;
    if (!input) return;
    const token = input.value;
    input.value = "";
    if (!token.trim()) return toast.error("Please paste a token");
    setBusy(true);
    props.onBusyChange?.(true);
    setError(null);
    try {
      const res = await api.authLogin(props.profileId, token);
      loginToast(props.host, res);
      props.onLoggedIn(res.status);
    } catch (err) {
      setError(parseError(errorText(err), "Could not sign in"));
    } finally {
      setBusy(false);
      props.onBusyChange?.(false);
    }
  };

  return (
    <div className="flex flex-col gap-2">
      <form onSubmit={submit} className="flex flex-wrap gap-1.5">
        <TokenInput ref={ref} forge={props.forge} autoFocus={props.autoFocus} />
        <Button type="submit" size="sm" disabled={busy}>
          {busy && <Spinner />} Sign in
        </Button>
        {props.onCancel && (
          <Button type="button" size="sm" variant="ghost" disabled={busy} onClick={props.onCancel}>
            Cancel
          </Button>
        )}
      </form>
      <AnimatePresence>{error && <ErrorPanel key={error.title + error.body} error={error} onDismiss={() => setError(null)} />}</AnimatePresence>
      {props.note && <Muted className="text-amber-700 dark:text-amber-400">{props.note}</Muted>}
      <TokenHelp forge={props.forge} host={props.host} />
    </div>
  );
}
