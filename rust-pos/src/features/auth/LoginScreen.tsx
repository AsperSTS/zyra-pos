import { useCallback, useEffect, useState } from "react";
import { Delete, Fingerprint, Lock, LogIn, ShieldAlert, User } from "lucide-react";
import { api, AppError, sensorName, type BiometricStatus } from "../../api";
import type { AuthUser } from "../../bindings";
import { Badge, Button, Spinner, cn } from "../../components/ui";
import { roleLabel } from "../../lib/format";
import { useAuth } from "./AuthContext";

export function LoginScreen() {
  const { login, loginBiometric } = useAuth();
  const [users, setUsers] = useState<AuthUser[]>([]);
  const [selectedUser, setSelectedUser] = useState<AuthUser | null>(null);
  const [pin, setPin] = useState("");
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [loadingUsers, setLoadingUsers] = useState(true);
  const [bio, setBio] = useState<BiometricStatus | null>(null);
  const [enableBioCheckbox, setEnableBioCheckbox] = useState(false);

  const refreshBio = useCallback(async (userId: string) => {
    try {
      setBio(await api.biometricStatus(userId));
    } catch {
      setBio(null);
    }
  }, []);

  useEffect(() => {
    setEnableBioCheckbox(false);
    if (selectedUser) void refreshBio(selectedUser.id);
  }, [selectedUser, refreshBio]);

  const loadUsers = useCallback(async () => {
    try {
      const list = await api.listLoginUsers();
      setUsers(list);
      if (list.length === 1 && list[0]) {
        setSelectedUser(list[0]);
      }
    } catch (err) {
      setError("No se pudieron cargar los usuarios.");
    } finally {
      setLoadingUsers(false);
    }
  }, []);

  useEffect(() => {
    void loadUsers();
  }, [loadUsers]);

  const handleBiometricAuth = async () => {
    if (!selectedUser) return;
    setError("");
    try {
      await loginBiometric(selectedUser.id);
    } catch (err) {
      setError(err instanceof AppError ? err.message : "No se pudo usar la huella. Use su PIN.");
      void refreshBio(selectedUser.id);
    }
  };

  const handleDigit = useCallback(
    (digit: string) => {
      setError("");
      setPin((prev) => (prev.length < 4 ? prev + digit : prev));
    },
    [],
  );

  const handleBackspace = useCallback(() => {
    setError("");
    setPin((prev) => prev.slice(0, -1));
  }, []);

  const handleClear = useCallback(() => {
    setError("");
    setPin("");
  }, []);

  const handleSubmit = useCallback(async () => {
    if (!selectedUser) {
      setError("Seleccione un usuario para ingresar.");
      return;
    }
    if (pin.length < 4) {
      setError("El PIN debe tener al menos 4 dígitos.");
      return;
    }
    setSubmitting(true);
    setError("");
    try {
      await login(selectedUser.username, pin);
      // El atajo se activa con el PIN recién escrito y una lectura del sensor (R61).
      if (enableBioCheckbox && bio?.available && !bio.enabled) {
        await api.enableBiometric(pin).catch(() => undefined);
      }
    } catch (err) {
      if (err instanceof AppError) {
        setError(err.message);
      } else {
        setError("Error al iniciar sesión.");
      }
      setPin("");
    } finally {
      setSubmitting(false);
    }
  }, [selectedUser, pin, login, enableBioCheckbox, bio]);

  // R50: el PIN es de 4 dígitos; al completar el cuarto se entra sin buscar el botón.
  useEffect(() => {
    if (pin.length === 4 && selectedUser && !submitting) void handleSubmit();
    // Solo al completar el PIN; handleSubmit cambia en cada dígito.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pin]);

  // Soporte directo para teclado físico
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key >= "0" && e.key <= "9") {
        handleDigit(e.key);
      } else if (e.key === "Backspace") {
        handleBackspace();
      } else if (e.key === "Enter") {
        void handleSubmit();
      } else if (e.key === "Escape") {
        handleClear();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleDigit, handleBackspace, handleSubmit, handleClear]);

  if (loadingUsers) {
    return (
      <div className="grid h-full place-items-center bg-ink text-paper">
        <div className="flex items-center gap-2 text-sm text-muted">
          <Spinner /> Cargando usuarios…
        </div>
      </div>
    );
  }

  return (
    <div className="grid h-full place-items-center bg-ink p-4 text-paper">
      <div className="w-full max-w-sm rounded-2xl border border-line bg-surface p-6 shadow-xl">
        <div className="text-center">
          <div className="mx-auto grid h-12 w-12 place-items-center rounded-2xl border border-line bg-card text-lime">
            <Lock size={22} />
          </div>
          <h1 className="mt-3 text-lg font-bold tracking-tight">Acceso a terminal</h1>
          <p className="mt-1 text-xs text-muted">
            {selectedUser ? `PIN para ${selectedUser.name}` : "Seleccione su usuario"}
          </p>
        </div>

        {/* Selector de usuarios si hay más de uno */}
        {users.length > 1 && (
          <div className="mt-4 flex gap-2 overflow-x-auto pb-1 no-scrollbar">
            {users.map((u) => {
              const active = selectedUser?.id === u.id;
              return (
                <button
                  key={u.id}
                  onClick={() => {
                    setSelectedUser(u);
                    setPin("");
                    setError("");
                  }}
                  className={cn(
                    "flex min-w-[90px] flex-1 flex-col items-center gap-1.5 rounded-xl border p-2.5 text-xs transition-colors",
                    active
                      ? "border-lime/40 bg-lime/10 text-paper font-semibold"
                      : "border-control-line bg-surface text-muted hover:text-paper",
                  )}
                >
                  <User size={18} className={active ? "text-lime" : "text-muted"} />
                  <span className="truncate max-w-[80px]">{u.name}</span>
                  <Badge tone={active ? "lime" : "muted"}>{roleLabel(u.role)}</Badge>
                </button>
              );
            })}
          </div>
        )}

        {/* Puntos de PIN */}
        <div role="status" aria-label={`PIN: ${pin.length} de 4 dígitos`} className="mt-5 flex justify-center gap-3">
          {[0, 1, 2, 3].map((idx) => {
            const filled = pin.length > idx;
            return (
              <span
                key={idx}
                className={cn(
                  "h-3.5 w-3.5 rounded-full border transition-all duration-150",
                  filled
                    ? "scale-110 border-lime bg-lime shadow-[0_0_8px_rgba(198,242,78,0.5)]"
                    : "border-line bg-card",
                )}
              />
            );
          })}
        </div>

        {/* Mensaje de error o bloqueo (R50) */}
        {error && (
          <div role="alert" className="mt-4 flex items-center gap-2 rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            <ShieldAlert size={16} className="shrink-0" />
            <span>{error}</span>
          </div>
        )}

        {/* Teclado numérico grande (mínimo 48px por botón) */}
        <div className="mt-5 grid grid-cols-3 gap-2">
          {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map((num) => (
            <button
              key={num}
              onClick={() => handleDigit(num)}
              className="h-13 rounded-xl border border-control-line bg-surface text-lg font-bold text-paper transition-colors hover:bg-line-soft active:scale-[0.97]"
            >
              {num}
            </button>
          ))}
          <button
            onClick={handleClear}
            className="h-13 rounded-xl border border-control-line bg-surface text-xs font-semibold text-muted hover:bg-line-soft hover:text-paper"
          >
            Limpiar
          </button>
          <button
            onClick={() => handleDigit("0")}
            className="h-13 rounded-xl border border-control-line bg-surface text-lg font-bold text-paper hover:bg-line-soft active:scale-[0.97]"
          >
            0
          </button>
          <button
            onClick={handleBackspace}
            aria-label="Borrar dígito"
            className="grid h-13 place-items-center rounded-xl border border-control-line bg-surface text-muted hover:bg-line-soft hover:text-paper"
          >
            <Delete size={20} />
          </button>
        </div>

        <div className="mt-4 flex flex-col gap-2">
          {selectedUser && bio?.available && bio.enabled && !bio.locked && (
            <Button
              type="button"
              variant="secondary"
              onClick={() => void handleBiometricAuth()}
              className="w-full"
            >
              <Fingerprint size={16} className="text-lime" /> Entrar con {bio ? sensorName(bio.kind) : "huella"}
            </Button>
          )}

          <Button
            onClick={() => void handleSubmit()}
            disabled={submitting || pin.length < 4 || !selectedUser}
            className="w-full h-12"
          >
            {submitting ? <Spinner /> : <LogIn size={18} />} Entrar
          </Button>

          {/* Activar la huella: solo en el teléfono y después de entrar con PIN (T4.6, R61) */}
          {selectedUser && bio?.available && !bio.enabled && (
            <label className="flex cursor-pointer items-center justify-center gap-2 pt-2 text-xs text-muted">
              <input
                type="checkbox"
                checked={enableBioCheckbox}
                onChange={(e) => setEnableBioCheckbox(e.target.checked)}
                className="rounded border-line bg-card text-lime focus:ring-0"
              />
              <Fingerprint size={14} className="text-lime" />
              <span>Usar {sensorName(bio.kind)} para entrar en este teléfono</span>
            </label>
          )}
          {selectedUser && bio?.available && bio.enabled && bio.locked && (
            <p className="pt-1 text-center text-xs text-muted">
              {sensorName(bio.kind)} se bloqueó por fallos. Entre con su PIN para volver a usarlo.
            </p>
          )}
        </div>
      </div>
    </div>
  );
}
