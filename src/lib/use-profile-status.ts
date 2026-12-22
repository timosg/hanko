import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText, type AuthStatus, type CheckReport, type ProfileView } from "@/api";
import { useAction } from "@/lib/use-action";

/** Live status of one profile, shared by the header lights and the tabs. */
export function useProfileStatus(profile: ProfileView) {
  const [keyExists, setKeyExists] = useState<boolean | null>(null);
  const [auth, setAuthState] = useState<AuthStatus | null>(null);
  // Why the last glab/gh check failed; `auth` is null then, but nothing is loading.
  const [authError, setAuthError] = useState<string | null>(null);
  const [authLoading, setAuthLoading] = useState(false);
  const [report, setReport] = useState<CheckReport | null>(null);
  const check = useAction();
  // Only the newest auth result may be shown: a check that started before a login or
  // logout finished must not overwrite that result.
  const authRun = useRef(0);
  const keyRun = useRef(0);
  const { id, forge, forgeHost, sshKeyPath } = profile;

  const refreshKey = useCallback(async () => {
    const run = ++keyRun.current;
    if (!sshKeyPath) return setKeyExists(null);
    let exists: boolean | null;
    try {
      exists = await api.sshKeyExists(sshKeyPath);
    } catch {
      exists = null;
    }
    if (keyRun.current === run) setKeyExists(exists);
  }, [sshKeyPath]);

  const refreshAuth = useCallback(async () => {
    const run = ++authRun.current;
    if (!forge || !forgeHost) {
      setAuthState(null);
      setAuthError(null);
      return;
    }
    setAuthLoading(true);
    try {
      const s = await api.authStatus(id);
      if (authRun.current === run) {
        setAuthState(s);
        setAuthError(null);
      }
    } catch (e) {
      if (authRun.current === run) {
        setAuthState(null);
        setAuthError(errorText(e));
      }
    } finally {
      if (authRun.current === run) setAuthLoading(false);
    }
  }, [id, forge, forgeHost]);

  /** A result from login/logout: newer than any check still running. */
  const setAuth = useCallback((s: AuthStatus | null) => {
    authRun.current++;
    setAuthLoading(false);
    setAuthState(s);
    setAuthError(null);
  }, []);

  useEffect(() => {
    refreshKey();
  }, [refreshKey]);
  // Another folder or server: forget the old state.
  useEffect(() => {
    setAuthState(null);
    setAuthError(null);
  }, [id, forge, forgeHost]);
  // Check again on every reload of the profile (e.g. "Alles neu prüfen").
  useEffect(() => {
    refreshAuth();
  }, [refreshAuth, profile]);
  useEffect(() => setReport(null), [id]);

  const runChecks = useCallback(async () => {
    const r = await check.run(() => api.runChecks(id), "Check fehlgeschlagen");
    if (r) setReport(r);
    return r;
  }, [check, id]);

  return {
    keyExists,
    refreshKey,
    auth,
    authError,
    setAuth,
    authLoading,
    refreshAuth,
    report,
    checking: check.busy,
    runChecks,
  };
}

export type ProfileStatus = ReturnType<typeof useProfileStatus>;
