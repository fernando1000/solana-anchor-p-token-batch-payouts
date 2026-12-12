import {
  AccountRole,
  address,
  appendTransactionMessageInstruction,
  compileTransaction,
  createSolanaRpc,
  createTransactionMessage,
  getBase58Decoder,
  getBase64EncodedWireTransaction,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signAndSendTransactionMessageWithSigners,
  type Instruction,
  type Signature,
  type TransactionSendingSigner,
} from "@solana/kit";
import { fetchToken } from "@solana-program/token";
import devnet from "./devnet.json";
import { getPayBatchInstruction, getPayEachInstruction } from "./generated";

export const RPC_URL = import.meta.env.VITE_RPC_URL ?? "https://api.devnet.solana.com";
export const rpc = createSolanaRpc(RPC_URL);

// Written by scripts/setup.ts: the test mint, Phantom's token account and the five recipients.
const MINT = address(devnet.mint);
const SOURCE = address(devnet.source);
export const RECIPIENTS = devnet.recipients.map((recipient) => address(recipient));

// Recipient 1 gets 1 token, recipient 2 gets 2, and so on. 6 decimals: 1 token is 10^6 base units.
const ONE_TOKEN = 10n ** 6n;
export const AMOUNTS = RECIPIENTS.map((_, i) => BigInt(i + 1) * ONE_TOKEN);

// Simulates first: if a program would reject the transaction, the wallet never opens.
// Then the wallet signs and sends it, and we wait until the network confirms it.
async function send(signer: TransactionSendingSigner, instruction: Instruction) {
  const { value: blockhash } = await rpc.getLatestBlockhash().send();
  const message = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayerSigner(signer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(blockhash, m),
    (m) => appendTransactionMessageInstruction(instruction, m),
  );
  const unsigned = getBase64EncodedWireTransaction(compileTransaction(message));
  const { value: simulation } = await rpc
    .simulateTransaction(unsigned, { encoding: "base64", sigVerify: false })
    .send();
  if (simulation.err) throw new Error(errorMessage(simulation.logs));
  const signature = getBase58Decoder().decode(
    await signAndSendTransactionMessageWithSigners(message),
  ) as Signature;
  for (let i = 0; i < 60; i++) {
    const { value } = await rpc.getSignatureStatuses([signature]).send();
    if (value[0]?.err) throw new Error(JSON.stringify(value[0].err));
    if (value[0]?.confirmationStatus === "confirmed") return signature;
    if (value[0]?.confirmationStatus === "finalized") return signature;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  throw new Error(`Transaction not confirmed: ${signature}`);
}

// Our program logs "Error Message: ...", and the token program logs "Error: ...".
function errorMessage(logs: readonly string[] | null) {
  const anchor = logs?.find((log) => log.includes("Error Message: "));
  if (anchor) return anchor.split("Error Message: ")[1].replace(/\.$/, "");
  const token = logs?.find((log) => log.startsWith("Program log: Error: "));
  if (token) return token.replace("Program log: ", "");
  return "Transaction failed";
}

export async function loadBalances() {
  const accounts = await Promise.all(RECIPIENTS.map((recipient) => fetchToken(rpc, recipient)));
  return accounts.map((account) => account.data.amount);
}

// Base units to text: 1500000 is "1.5".
export function toUi(amount: bigint) {
  const whole = amount / ONE_TOKEN;
  const fraction = (amount % ONE_TOKEN).toString().padStart(6, "0").replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : `${whole}`;
}

// The recipients are remaining accounts, so they aren't in the IDL. We append them to the
// instruction: writable, not signers, in the same order as the amounts.
function withRecipients(instruction: Instruction): Instruction {
  const recipients = RECIPIENTS.map((address) => ({ address, role: AccountRole.WRITABLE }));
  return { ...instruction, accounts: [...(instruction.accounts ?? []), ...recipients] };
}

export function payEach(signer: TransactionSendingSigner) {
  const instruction = getPayEachInstruction({
    payer: signer,
    mint: MINT,
    source: SOURCE,
    amounts: AMOUNTS,
  });
  return send(signer, withRecipients(instruction));
}

export function payBatch(signer: TransactionSendingSigner) {
  const instruction = getPayBatchInstruction({
    payer: signer,
    mint: MINT,
    source: SOURCE,
    amounts: AMOUNTS,
  });
  return send(signer, withRecipients(instruction));
}

// The cost measured by the network: compute units consumed, from the transaction's meta.
export async function computeUnits(signature: Signature) {
  const transaction = await rpc
    .getTransaction(signature, {
      commitment: "confirmed",
      encoding: "json",
      maxSupportedTransactionVersion: 0,
    })
    .send();
  return transaction?.meta?.computeUnitsConsumed;
}
