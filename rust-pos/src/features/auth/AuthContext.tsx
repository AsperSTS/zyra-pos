import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { api, AppError } from "../../api";
import { onSessionExpired } from "../../api/client";
import type { AuthUser, SetupBusinessInput } from "../../bindings";

interface AuthContextValue {
  user: AuthUser | null;
  needsSetup: boolean;
  loading: boolean;
  error: string;
  login: (username: string, pin: string) => Promise<AuthUser>;
  loginBiometric: (userId: string) => Promise<AuthUser>;
  logout: () => Promise<void>;
  /** Crea el negocio y, si se da `beforeEnter`, lo ejecuta antes de abrir la app (p. ej. importar Eleventa). */
  completeSetup: (input: SetupBusinessInput, beforeEnter?: () => Promise<void>) => Promise<AuthUser>;
  /** Abre la app con el dueño ya creado cuando `beforeEnter` falló y se decide continuar. */
  enterAfterSetup: () => void;
  refreshSession: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

const INACTIVITY_TIMEOUT_MS = 15 * 60 * 1000; // 15 minutos (R59)

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<AuthUser | null>(null);
  const [needsSetup, setNeedsSetup] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const timerRef = useRef<number | null>(null);
  const pendingOwner = useRef<AuthUser | null>(null);

  const resetTimer = useCallback(() => {
    if (timerRef.current) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(async () => {
      try {
        await api.logout();
      } catch {
        // Ignorar fallo de red local al expirar
      }
      setUser(null);
    }, INACTIVITY_TIMEOUT_MS);
  }, []);

  const refreshSession = useCallback(async () => {
    try {
      const setup = await api.needsInitialSetup();
      setNeedsSetup(setup);
      if (!setup) {
        const session = await api.currentSession();
        setUser(session);
        if (session) resetTimer();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [resetTimer]);

  useEffect(() => {
    void refreshSession();
  }, [refreshSession]);

  // Si el backend rechaza una acción por sesión vencida, se vuelve a pedir PIN.
  useEffect(() => onSessionExpired(() => setUser(null)), []);

  useEffect(() => {
    if (!user) return;
    const onActivity = () => resetTimer();
    window.addEventListener("keydown", onActivity);
    window.addEventListener("touchstart", onActivity);
    window.addEventListener("mousedown", onActivity);
    return () => {
      window.removeEventListener("keydown", onActivity);
      window.removeEventListener("touchstart", onActivity);
      window.removeEventListener("mousedown", onActivity);
      if (timerRef.current) window.clearTimeout(timerRef.current);
    };
  }, [user, resetTimer]);

  const login = useCallback(
    async (username: string, pin: string) => {
      setError("");
      try {
        const logged = await api.login(username, pin);
        setUser(logged);
        resetTimer();
        return logged;
      } catch (err) {
        const msg = err instanceof AppError ? err.message : String(err);
        setError(msg);
        throw err;
      }
    },
    [resetTimer],
  );

  const loginBiometric = useCallback(
    async (userId: string) => {
      setError("");
      const logged = await api.loginBiometric(userId);
      setUser(logged);
      resetTimer();
      return logged;
    },
    [resetTimer],
  );

  const logout = useCallback(async () => {
    try {
      await api.logout();
    } finally {
      setUser(null);
      if (timerRef.current) window.clearTimeout(timerRef.current);
    }
  }, []);

  const completeSetup = useCallback(
    async (input: SetupBusinessInput, beforeEnter?: () => Promise<void>) => {
      setError("");
      const owner = pendingOwner.current ?? (await api.initialSetup(input));
      pendingOwner.current = owner;
      if (beforeEnter) await beforeEnter();
      pendingOwner.current = null;
      setNeedsSetup(false);
      setUser(owner);
      resetTimer();
      return owner;
    },
    [resetTimer],
  );

  const enterAfterSetup = useCallback(() => {
    const owner = pendingOwner.current;
    if (!owner) return;
    pendingOwner.current = null;
    setNeedsSetup(false);
    setUser(owner);
    resetTimer();
  }, [resetTimer]);

  return (
    <AuthContext.Provider
      value={{
        user,
        needsSetup,
        loading,
        error,
        login,
        loginBiometric,
        logout,
        completeSetup,
        enterAfterSetup,
        refreshSession,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth debe usarse dentro de AuthProvider");
  return ctx;
}
