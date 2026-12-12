import { useCallback, useEffect, useState } from "react";
import type { Signature } from "@solana/kit";
import { useWalletAccountTransactionSendingSigner } from "@solana/react";
import type { UiWalletAccount } from "@wallet-standard/react";
import {
  AMOUNTS,
  computeUnits,
  loadBalances,
  payBatch,
  payEach,
  RECIPIENTS,
  toUi,
} from "./payouts";

type Kind = "each" | "batch";
type Result = { signature: Signature; units: bigint | undefined };

const LABELS: Record<Kind, string> = { each: "One CPI each", batch: "One batch" };

const short = (address: string) => `${address.slice(0, 4)}…${address.slice(-4)}`;
const explorer = (path: string) => `https://explorer.solana.com/${path}?cluster=devnet`;

export function Payouts({ account }: { account: UiWalletAccount }) {
  const signer = useWalletAccountTransactionSendingSigner(account, "solana:devnet");

  const [balances, setBalances] = useState<bigint[] | null>(null);
  const [results, setResults] = useState<Partial<Record<Kind, Result>>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => setBalances(await loadBalances()), []);

  useEffect(() => {
    refresh().catch((e) => setError(String(e)));
  }, [refresh]);

  async function pay(kind: Kind) {
    setBusy(true);
    setError(null);
    try {
      const signature = await (kind === "each" ? payEach(signer) : payBatch(signer));
      const units = await computeUnits(signature);
      setResults((previous) => ({ ...previous, [kind]: { signature, units } }));
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="card stack">
      <h2 className="label">Recipients</h2>
      <ol className="recipients">
        {RECIPIENTS.map((recipient, i) => (
          <li key={recipient}>
            <a href={explorer(`address/${recipient}`)} target="_blank" rel="noreferrer">
              {short(recipient)}
            </a>
            <span className="amount">+{toUi(AMOUNTS[i])}</span>
            <strong>{balances ? toUi(balances[i]) : "…"}</strong>
          </li>
        ))}
      </ol>

      <div className="row">
        <button className="primary" disabled={busy} onClick={() => pay("each")}>
          Pay 5 · one CPI each
        </button>
        <button className="primary" disabled={busy} onClick={() => pay("batch")}>
          Pay 5 · one batch
        </button>
      </div>

      <h2 className="label">Compute units</h2>
      <dl className="numbers two">
        {(["each", "batch"] as const).map((kind) => (
          <div key={kind}>
            <dt>{LABELS[kind]}</dt>
            <dd>{results[kind]?.units?.toLocaleString("en-US") ?? "—"}</dd>
            {results[kind] && (
              <a href={explorer(`tx/${results[kind].signature}`)} target="_blank" rel="noreferrer">
                View transaction
              </a>
            )}
          </div>
        ))}
      </dl>

      {error && <p className="error">{error}</p>}
    </section>
  );
}
