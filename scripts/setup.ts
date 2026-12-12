import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import {
  address,
  appendTransactionMessageInstructions,
  assertIsTransactionWithBlockhashLifetime,
  createKeyPairSignerFromBytes,
  createSolanaRpc,
  createSolanaRpcSubscriptions,
  createTransactionMessage,
  generateKeyPairSigner,
  pipe,
  sendAndConfirmTransactionFactory,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransactionMessageWithSigners,
  type Address,
  type Instruction,
  type KeyPairSigner,
} from "@solana/kit";
import { getCreateAccountInstruction } from "@solana-program/system";
import {
  findAssociatedTokenPda,
  getCreateAssociatedTokenIdempotentInstructionAsync,
  getInitializeMint2Instruction,
  getMintSize,
  getMintToInstruction,
  TOKEN_PROGRAM_ADDRESS,
} from "@solana-program/token";

const RPC_URL = process.env.RPC_URL ?? "https://api.devnet.solana.com";
const WS_URL = process.env.WS_URL ?? "wss://api.devnet.solana.com";
const rpc = createSolanaRpc(RPC_URL);
const rpcSubscriptions = createSolanaRpcSubscriptions(WS_URL);
const sendAndConfirm = sendAndConfirmTransactionFactory({ rpc, rpcSubscriptions });

// My Phantom wallet (account Main): it gets the tokens and pays the recipients in the front end.
const PHANTOM = address(process.env.PHANTOM ?? "2dgM5FaqpzW8w5SPX8hHf8acoBMjEfLPeU4EuATVQDuj");
const DECIMALS = 6;
const ONE_TOKEN = 10n ** 6n;

async function send(payer: KeyPairSigner, instructions: Instruction[]) {
  const { value: blockhash } = await rpc.getLatestBlockhash().send();
  const message = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayerSigner(payer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(blockhash, m),
    (m) => appendTransactionMessageInstructions(instructions, m),
  );
  const transaction = await signTransactionMessageWithSigners(message);
  assertIsTransactionWithBlockhashLifetime(transaction);
  await sendAndConfirm(transaction, { commitment: "confirmed" });
}

async function tokenAccount(owner: Address, mint: Address) {
  const [ata] = await findAssociatedTokenPda({ owner, mint, tokenProgram: TOKEN_PROGRAM_ADDRESS });
  return ata;
}

// The wallet that deployed the program pays for everything here.
const secret = JSON.parse(readFileSync(`${homedir()}/.config/solana/id.json`, "utf8"));
const payer = await createKeyPairSignerFromBytes(new Uint8Array(secret));

// A test token of the SPL Token program: the same address p-token runs at.
const mint = await generateKeyPairSigner();
const space = BigInt(getMintSize());
const lamports = await rpc.getMinimumBalanceForRentExemption(space).send();
await send(payer, [
  getCreateAccountInstruction({
    payer,
    newAccount: mint,
    lamports,
    space,
    programAddress: TOKEN_PROGRAM_ADDRESS,
  }),
  getInitializeMint2Instruction({
    mint: mint.address,
    decimals: DECIMALS,
    mintAuthority: payer.address,
  }),
]);

// 1,000 tokens for Phantom.
const source = await tokenAccount(PHANTOM, mint.address);
await send(payer, [
  await getCreateAssociatedTokenIdempotentInstructionAsync({
    payer,
    owner: PHANTOM,
    mint: mint.address,
  }),
  getMintToInstruction({
    mint: mint.address,
    token: source,
    mintAuthority: payer,
    amount: 1_000n * ONE_TOKEN,
  }),
]);

// Five recipients: new wallets, each with a token account for this mint.
const recipients: Address[] = [];
const createAccounts: Instruction[] = [];
for (let i = 0; i < 5; i++) {
  const wallet = (await generateKeyPairSigner()).address;
  createAccounts.push(
    await getCreateAssociatedTokenIdempotentInstructionAsync({
      payer,
      owner: wallet,
      mint: mint.address,
    }),
  );
  recipients.push(await tokenAccount(wallet, mint.address));
}
await send(payer, createAccounts);

// The front end reads these addresses.
mkdirSync("app/src", { recursive: true });
const devnet = { mint: mint.address, source, recipients };
writeFileSync("app/src/devnet.json", JSON.stringify(devnet, null, 2) + "\n");

console.log(`Mint:   ${mint.address}`);
console.log(`Source: ${source} (Phantom, 1000 tokens)`);
recipients.forEach((recipient, i) => console.log(`Recipient ${i + 1}: ${recipient}`));
