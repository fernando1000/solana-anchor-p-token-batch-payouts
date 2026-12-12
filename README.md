# p-token on Solana: Benchmark and Batch Payouts (Anchor + Rust)

p-token is the SPL Token program rewritten with Pinocchio and switched on at the same address through a feature gate (SIMD-0266). This repository measures it and uses it. A **LiteSVM** benchmark runs the same transfer on the old SPL Token program and on p-token. A program built with **Anchor 1.2.2** pays five recipients, first with one CPI per recipient and then with a single CPI that uses p-token's new `batch` instruction. The program is deployed to **devnet** and used from a small **React + Vite** front end, built with a **Codama**-generated client and **@solana/kit**, that reads the real compute units of each transaction.

![Demo: connecting Phantom on devnet, paying five recipients with one CPI each (14,410 CU), then with one batch CPI (10,052 CU)](docs/demo.gif)

**Full video tutorial on YouTube (22 min):** https://youtu.be/uvlNTMycjkY

---

## What it does

| Instruction | What happens on-chain |
|-------------|-----------------------|
| `pay_each`  | Pays every recipient from the payer's token account, with one `transfer_checked` CPI per recipient. |
| `pay_batch` | Pays every recipient with a single CPI to the token program's `batch` instruction, which runs one `TransferChecked` per recipient. |

Both take a list of amounts. The recipients' token accounts come in `remaining_accounts`, in the same order as the amounts.

Program ID on devnet: `BA3XgkSgxgXEcz98dv6hLAWrbCuqhegqRKZwxq7CV1cJ`

## What we measured

The benchmark (`tests/benchmark.rs`) loads the token program twice in LiteSVM, with the `replace_spl_token_with_p_token` feature on and off. Both copies run at the same address and start from the same state:

```
instruction       SPL Token  p-token   saved
Transfer               4644       76   98.4%
TransferChecked        6172      105   98.3%
```

Paying five recipients through our program, with p-token on:

| Instruction | Compute units (LiteSVM) | Compute units (devnet) |
|-------------|------------------------:|-----------------------:|
| `pay_each`  | 14,110 | 14,410 |
| `pay_batch` |  9,712 | 10,052 |

`pay_batch` saves about 4,400 compute units, almost a third. Every CPI has a base cost, and a batch pays it once instead of once per recipient. The devnet numbers come from `computeUnitsConsumed` in each transaction's metadata. They are slightly higher because the wallet adds a Compute Budget instruction to the transaction.

## How the batch CPI works

Anchor has no helper for `batch`, so the program builds the instruction by hand. The data is `[255]` followed, for each inner instruction, by its number of accounts, the length of its data, and the data itself. The accounts of all inner instructions are concatenated in order:

```rust
let mut data = vec![BATCH]; // 255
for amount in amounts {
    data.extend([TRANSFER_CHECKED_ACCOUNTS, TRANSFER_CHECKED_DATA_LEN]); // 4 accounts, 10 bytes
    data.push(TRANSFER_CHECKED); // 12
    data.extend(amount.to_le_bytes());
    data.push(accounts.mint.decimals);
}

// Each inner instruction takes its own four accounts, in TransferChecked order.
let mut metas = Vec::new();
for destination in recipients {
    metas.extend([
        AccountMeta::new(accounts.source.key(), false),
        AccountMeta::new_readonly(accounts.mint.key(), false),
        AccountMeta::new(destination.key(), false),
        AccountMeta::new_readonly(accounts.payer.key(), true),
    ]);
}
```

The full instruction is in [`pay_batch.rs`](programs/payouts/src/instructions/pay_batch.rs). It is sent with `invoke` and a raw `Instruction`. If an inner instruction gets a short account list, the token program reads the wrong accounts and the transaction fails (the video shows the `IncorrectProgramId` error you get).

## Checks and errors

- `token::mint = mint` and `token::authority = payer` on the source account: the payer can only pay from their own token account, in that mint.
- Custom errors with `require!`: `NoRecipients` (empty list) and `LengthMismatch` (the number of amounts differs from the number of recipients).
- `transfer_checked` checks the mint and its decimals on every transfer.

## Tests (LiteSVM, in Rust)

The tests run the compiled program inside a fast in-process Solana runtime:

- `transfer_cost`: the benchmark above. p-token must cost less than SPL Token for `Transfer` and `TransferChecked`
- `pay_each_pays_everyone`: five recipients get 1 to 5 tokens. Prints the compute units
- `pay_batch_pays_everyone`: the same payout with one batch CPI. Prints the compute units
- `no_recipients_fails`
- `length_mismatch_fails`
- `batch_fails_on_old_token_program`: with p-token off, the old program rejects `batch` as an invalid instruction

## Project structure

```
programs/payouts/
  src/
    lib.rs                    # program entry point and instructions
    error.rs                  # custom errors
    instructions/pay_each.rs  # one transfer_checked CPI per recipient
    instructions/pay_batch.rs # one batch CPI, data built by hand
  tests/
    benchmark.rs              # SPL Token vs p-token, same transfer
    payouts.rs                # pay_each vs pay_batch, failure cases
scripts/setup.ts              # devnet test mint, your tokens and five recipients
app/                          # React + Vite front end
  src/generated/              # client generated from the IDL with Codama
  src/payouts.ts              # transactions and compute units with @solana/kit
  src/Payouts.tsx             # the UI
```

## Running it

### Requirements

- Rust (the toolchain is pinned in `rust-toolchain.toml`)
- Solana CLI 3.x (Agave) and Anchor CLI 1.2.2 (via `avm`)
- Node.js 24 and npm
- A wallet such as Phantom, set to devnet

### Program

```bash
anchor build
anchor test          # runs the LiteSVM tests (cargo test)
```

To deploy your own copy, use your own program ID:

```bash
anchor keys sync     # writes your program keypair's address into lib.rs and Anchor.toml
anchor build
solana airdrop 2 --url devnet
anchor deploy        # the cluster is set to devnet in Anchor.toml
```

### Test tokens on devnet

The script creates a test mint, puts 1,000 tokens in your wallet's token account, creates five recipients, and writes their addresses to `app/src/devnet.json`. The fees are paid by the Solana CLI wallet (`~/.config/solana/id.json`). Set `PHANTOM` to your wallet's address:

```bash
npm install
PHANTOM=<your wallet address> npx tsx scripts/setup.ts
```

### Front end

```bash
cd app
npm install
npx codama run js    # regenerates the client from target/idl/payouts.json
npm run dev
```

Open the local URL, connect your wallet on devnet, and click both buttons. The RPC endpoint defaults to `https://api.devnet.solana.com` and can be changed with `VITE_RPC_URL`.

---

Made by Fernando Santos · [YouTube tutorial](https://youtu.be/uvlNTMycjkY) · [LinkedIn](https://www.linkedin.com/in/fernando-blockchain)
