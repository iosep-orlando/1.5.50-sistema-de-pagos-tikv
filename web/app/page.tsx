"use client";
// Página única: elegir cuenta, emparejar el celular, transferir y ver el TANGLE.
// Todo pasa en el navegador: las claves se derivan acá y nunca salen de esta página.

import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from "react";

import { AccountPanel } from "@/components/AccountPanel";
import { History } from "@/components/History";
import { PairingCard } from "@/components/PairingCard";
import { TangleView } from "@/components/TangleView";
import { TransferPanel } from "@/components/TransferPanel";
import { type Endpoints, endpoints, newRoomCode } from "@/lib/config";
import { flowReducer, initialFlow } from "@/lib/flow";
import { type Account, PaymentClient, RpcError, type TangleStats, type Transaction, deriveAccount, signApproval } from "@/lib/sdk";
import { useComm } from "@/lib/useComm";

const ACCOUNTS = 10;
const POLL_MS = 2500;

/** localStorage puede no existir o fallar (modo privado): nunca debe romper la página. */
const store = {
  get: (k: string) => {
    try {
      return window.localStorage.getItem(k);
    } catch {
      return null;
    }
  },
  set: (k: string, v: string) => {
    try {
      window.localStorage.setItem(k, v);
    } catch {
      /* sin persistencia: no pasa nada */
    }
  },
};

export default function Home() {
  const [ep, setEp] = useState<Endpoints | null>(null);
  const [room, setRoom] = useState("");
  const [active, setActive] = useState(0);
  useEffect(() => {
    setEp(endpoints());
    const saved = store.get("trama.room");
    const code = saved && /^[A-Z0-9]{6}$/.test(saved) ? saved : newRoomCode();
    store.set("trama.room", code);
    setRoom(code);
    setActive(Number(store.get("trama.account") ?? 0) % ACCOUNTS);
  }, []);

  const signers = useMemo(() => Array.from({ length: ACCOUNTS }, (_, i) => deriveAccount(i)), []);
  const addresses = useMemo(() => signers.map((s) => s.address), [signers]);
  const api = useMemo(() => (ep ? new PaymentClient(ep.rpc) : null), [ep]);

  const [accounts, setAccounts] = useState(new Map<string, Account>());
  const [stats, setStats] = useState<TangleStats | null>(null);
  const [feed, setFeed] = useState<Transaction[]>([]);
  const [history, setHistory] = useState<Transaction[]>([]);
  const [apiError, setApiError] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [now, setNow] = useState(() => Date.now());

  const refresh = useCallback(async () => {
    if (!api) return;
    try {
      const [accts, st, fd, hist] = await Promise.all([
        Promise.all(addresses.map((a) => api.getAccount(a))),
        api.getStats(),
        api.getTransactions({ limit: 36 }),
        api.getTransactions({ address: addresses[active], limit: 12 }),
      ]);
      setAccounts(new Map(accts.map((a) => [a.address.toLowerCase(), a])));
      setStats(st);
      setFeed(fd);
      setHistory(hist);
      setApiError(null);
      setNow(Date.now());
    } catch (e) {
      setApiError(e instanceof RpcError ? e.message : `No se pudo hablar con la API (${ep?.rpc}).`);
    } finally {
      setLoaded(true);
    }
  }, [api, addresses, active, ep]);

  useEffect(() => {
    refresh();
    const t = setInterval(refresh, POLL_MS);
    return () => clearInterval(t);
  }, [refresh]);

  // ---------- Flujo de aprobación ----------
  const [flow, dispatch] = useReducer(flowReducer, initialFlow);
  const sender = signers[active];
  const senderRef = useRef(sender);
  if (flow.phase === "idle") senderRef.current = sender;

  const comm = useComm(ep?.ws ?? null, room, (hash, approved) => dispatch({ type: "mobile_answer", hash, approved }));

  const requestApproval = useCallback(() => {
    if (!flow.hash || !flow.to || !flow.value) return;
    if (comm.request({ hash: flow.hash, from: senderRef.current.address, to: flow.to, value: flow.value, createdAt: Date.now() })) dispatch({ type: "notified" });
  }, [comm, flow.hash, flow.to, flow.value]);

  // Al quedar pendiente, y cada vez que se conecta un celular, se (re)envía el pedido.
  const lastMobiles = useRef(0);
  useEffect(() => {
    if (flow.phase === "waiting" && (!flow.mobileNotified || comm.peers.mobile > lastMobiles.current)) requestApproval();
    lastMobiles.current = comm.peers.mobile;
  }, [flow.phase, flow.mobileNotified, comm.peers.mobile, requestApproval]);

  const send = async (to: `0x${string}`, value: bigint) => {
    if (!api) return;
    dispatch({ type: "start", to, value: value.toString() });
    try {
      const hash = await api.send(senderRef.current, to, value);
      dispatch({ type: "sent", hash });
      refresh();
    } catch (e) {
      dispatch({ type: "error", message: (e as Error).message });
    }
  };

  // Cuando el móvil decide (o la web cancela), se firma el permiso y se avisa a la API.
  useEffect(() => {
    if (!api || !flow.hash) return;
    const action = flow.phase === "confirming" ? "confirm" : flow.phase === "cancelling" ? "cancel" : null;
    if (!action) return;
    const hash = flow.hash;
    (async () => {
      try {
        const sig = await signApproval(senderRef.current, action, hash);
        const tx = action === "confirm" ? await api.confirm(hash, sig) : await api.cancel(hash, sig);
        dispatch({ type: "settled", status: tx.status === "confirmed" ? "confirmed" : "cancelled" });
      } catch (e) {
        dispatch({ type: "error", message: (e as Error).message });
      } finally {
        refresh();
      }
    })();
  }, [api, flow.phase, flow.hash, refresh]);

  const myAcct = accounts.get(addresses[active].toLowerCase());
  const resume = async () => {
    const pending = myAcct?.pending;
    if (!api || !pending) return;
    senderRef.current = sender;
    const tx = await api.getTransaction(pending).catch(() => null);
    if (tx?.status === "pending") dispatch({ type: "resume", hash: tx.hash, to: tx.to, value: tx.value });
    else refresh();
  };

  const selectAccount = (i: number) => {
    setActive(i);
    store.set("trama.account", String(i));
  };
  const newRoom = () => {
    const code = newRoomCode();
    store.set("trama.room", code);
    setRoom(code);
  };

  return (
    <>
      <header className="cabecera-sitio">
        <div className="marco">
          <p className="marca">
            <svg viewBox="0 0 32 32" aria-hidden="true"><path d="M4 24 16 8 28 24" fill="none" stroke="#3346D3" strokeWidth="3" /><circle cx="16" cy="8" r="4" fill="#17202B" /><circle cx="4" cy="24" r="3.5" fill="#3346D3" /><circle cx="28" cy="24" r="3.5" fill="#3346D3" /></svg>
            Trama
          </p>
          <p className="lema">Pagos firmados en el navegador, aprobados desde el celular, guardados en TiKV.</p>
          <p className="aviso-practica">Sitio de práctica: las cuentas son las de prueba y el dinero no es real.</p>
        </div>
      </header>

      <main className="marco grilla">
        {apiError && (
          <div className="alerta" role="alert">
            <p>{apiError}</p>
            <p className="nota">Revisá que estén corriendo TiKV (<code>docker compose up -d</code>) y la API (<code>cd api &amp;&amp; cargo run</code>).</p>
            <button type="button" onClick={refresh}>Reintentar</button>
          </div>
        )}

        <div className="lateral">
          {!loaded ? <div className="panel esqueleto" aria-busy="true" aria-label="Cargando cuentas" /> : <AccountPanel addresses={addresses} accounts={accounts} active={active} onSelect={selectAccount} />}
          {ep && room && <PairingCard room={room} mobileUrl={ep.mobile} peers={comm.peers} status={comm.status} onNewRoom={newRoom} />}
        </div>

        <div className="principal">
          <TransferPanel
            from={addresses[active]}
            others={addresses.map((address, index) => ({ index, address })).filter((o) => o.index !== active)}
            balance={myAcct?.balance ?? null}
            hasPending={Boolean(myAcct?.pending) && flow.phase === "idle"}
            flow={flow}
            mobileReady={comm.peers.mobile > 0}
            notice={comm.notice}
            onSend={send}
            onCancel={() => dispatch({ type: "cancel" })}
            onReset={() => dispatch({ type: "reset" })}
            onResume={resume}
          />
          <TangleView txs={feed} stats={stats} highlight={flow.phase === "confirmed" ? flow.hash : undefined} />
          <History address={addresses[active]} txs={history} now={now} />
        </div>
      </main>
    </>
  );
}
