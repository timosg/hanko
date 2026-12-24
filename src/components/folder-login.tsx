// Signs a folder in, or switches its account: with a login that exists already on the same
// server, or with a new token. The old login is replaced only once the server accepts the new one.
import { useEffect, useState, type ComponentProps } from "react";
import { AnimatePresence } from "motion/react";
import { api, errorText, type ReusableLogin } from "@/api";
import { ErrorPanel, parseError, type ParsedError } from "@/components/error-panel";
import { LoginChoices, LoginsLoading } from "@/components/login-choices";
import { loginToast, TokenForm } from "@/components/token-form";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";

export function FolderLogin({ currentUser, ...props }: ComponentProps<typeof TokenForm> & { currentUser?: string | null }) {
  const { profileId, forge, host } = props;
  const [logins, setLogins] = useState<ReusableLogin[] | null>(null);
  const [selected, setSelected] = useState<ReusableLogin>();
  // Either way of signing in is running.
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ParsedError | null>(null);

  useEffect(() => {
    let current = true;
    const show = (l: ReusableLogin[]) => current && setLogins(l.filter((x) => x.forge === forge && x.host === host && x.source.profileId !== profileId));
    setLogins(null);
    setSelected(undefined);
    // Only an offer: without an answer, the token field is still there.
    api.reusableLogins().then(show, () => show([]));
    return () => {
      current = false;
    };
  }, [profileId, forge, host]);

  const reuse = async (login: ReusableLogin) => {
    setBusy(true);
    setError(null);
    try {
      const res = await api.authLoginFrom(profileId, login.source);
      loginToast(host, res);
      props.onLoggedIn(res.status);
    } catch (e) {
      setError(parseError(errorText(e), "Anmeldung fehlgeschlagen"));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      {logins === null && <LoginsLoading />}
      {!!logins?.length && (
        <LoginChoices
          logins={logins}
          selected={selected}
          currentUser={currentUser}
          disabled={busy}
          onSelect={(l) => {
            setSelected(l);
            setError(null);
          }}
        />
      )}
      {selected ? (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap gap-1.5">
            <Button size="sm" disabled={busy} onClick={() => reuse(selected)}>
              {busy && <Spinner />} Als {selected.user} anmelden
            </Button>
            {props.onCancel && (
              <Button size="sm" variant="ghost" disabled={busy} onClick={props.onCancel}>
                Abbrechen
              </Button>
            )}
          </div>
          <AnimatePresence>{error && <ErrorPanel key={error.title + error.body} error={error} onDismiss={() => setError(null)} />}</AnimatePresence>
        </div>
      ) : (
        <TokenForm {...props} onBusyChange={setBusy} />
      )}
    </div>
  );
}
