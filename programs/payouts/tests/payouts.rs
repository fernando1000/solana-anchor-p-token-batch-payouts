use {
    agave_feature_set::replace_spl_token_with_p_token,
    anchor_lang::{
        prelude::Pubkey,
        solana_program::{
            instruction::{AccountMeta, Instruction},
            program_pack::Pack,
            system_instruction,
        },
        InstructionData, ToAccountMetas,
    },
    anchor_spl::{
        associated_token::{
            get_associated_token_address,
            spl_associated_token_account::instruction::create_associated_token_account,
        },
        token::spl_token::{
            self,
            instruction::{initialize_mint2, mint_to},
            state::{Account, Mint},
        },
    },
    litesvm::{
        types::{TransactionMetadata, TransactionResult},
        LiteSVM,
    },
    payouts::{accounts, error::PayoutError, instruction},
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

const ONE_SOL: u64 = 1_000_000_000;

// With 6 decimals, one token is 10^6 base units.
const DECIMALS: u8 = 6;
const ONE_TOKEN: u64 = 10u64.pow(6);

struct Payout {
    svm: LiteSVM,
    alice: Keypair,
    mint: Pubkey,
    // Alice's token account, the one she pays from.
    source: Pubkey,
    // The token accounts (ATAs) of the five recipients.
    recipients: Vec<Pubkey>,
}

// Loads our program, funds Alice, creates a mint with 1,000 tokens in Alice's account,
// and five recipients with their token accounts.
// With p_token off, the token program address runs the old SPL Token code.
fn setup(p_token: bool) -> Payout {
    let mut features = LiteSVM::mainnet_feature_set();
    if !p_token {
        features.deactivate(&replace_spl_token_with_p_token::id());
    }
    let mut svm = LiteSVM::new()
        .with_feature_set(features)
        .with_default_programs();
    let program = include_bytes!(concat!(
        env!("CARGO_TARGET_TMPDIR"),
        "/../deploy/payouts.so"
    ));
    svm.add_program(payouts::id(), program).unwrap();

    let alice = Keypair::new();
    svm.airdrop(&alice.pubkey(), 10 * ONE_SOL).unwrap();

    let mint = Keypair::new();
    let id = &spl_token::ID;
    let lamports = svm.minimum_balance_for_rent_exemption(Mint::LEN);
    let source = get_associated_token_address(&alice.pubkey(), &mint.pubkey());
    let mut ixs = vec![
        system_instruction::create_account(
            &alice.pubkey(),
            &mint.pubkey(),
            lamports,
            Mint::LEN as u64,
            id,
        ),
        initialize_mint2(id, &mint.pubkey(), &alice.pubkey(), None, DECIMALS).unwrap(),
        create_associated_token_account(&alice.pubkey(), &alice.pubkey(), &mint.pubkey(), id),
        mint_to(
            id,
            &mint.pubkey(),
            &source,
            &alice.pubkey(),
            &[],
            1_000 * ONE_TOKEN,
        )
        .unwrap(),
    ];
    let mut recipients = Vec::new();
    for _ in 0..5 {
        let wallet = Pubkey::new_unique();
        ixs.push(create_associated_token_account(
            &alice.pubkey(),
            &wallet,
            &mint.pubkey(),
            id,
        ));
        recipients.push(get_associated_token_address(&wallet, &mint.pubkey()));
    }
    send(&mut svm, &ixs, &[&alice, &mint]).unwrap();

    Payout {
        svm,
        alice,
        mint: mint.pubkey(),
        source,
        recipients,
    }
}

// Sends the instructions in one transaction. The first signer pays the fee.
fn send(svm: &mut LiteSVM, ixs: &[Instruction], signers: &[&Keypair]) -> TransactionResult {
    svm.expire_blockhash();
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&signers[0].pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    svm.send_transaction(tx)
}

// Calls our program as Alice. The recipients go after the declared accounts,
// as remaining accounts: writable, not signers.
fn call(
    p: &mut Payout,
    data: Vec<u8>,
    mut metas: Vec<AccountMeta>,
    recipients: &[Pubkey],
) -> TransactionResult {
    metas.extend(recipients.iter().map(|r| AccountMeta::new(*r, false)));
    let ix = Instruction::new_with_bytes(payouts::id(), &data, metas);
    send(&mut p.svm, &[ix], &[&p.alice])
}

fn pay_each(p: &mut Payout, recipients: &[Pubkey], amounts: Vec<u64>) -> TransactionResult {
    let metas = accounts::PayEach {
        payer: p.alice.pubkey(),
        mint: p.mint,
        source: p.source,
        token_program: spl_token::ID,
    }
    .to_account_metas(None);
    call(
        p,
        instruction::PayEach { amounts }.data(),
        metas,
        recipients,
    )
}

fn pay_batch(p: &mut Payout, recipients: &[Pubkey], amounts: Vec<u64>) -> TransactionResult {
    let metas = accounts::PayBatch {
        payer: p.alice.pubkey(),
        mint: p.mint,
        source: p.source,
        token_program: spl_token::ID,
    }
    .to_account_metas(None);
    call(
        p,
        instruction::PayBatch { amounts }.data(),
        metas,
        recipients,
    )
}

fn balance(svm: &LiteSVM, token_account: &Pubkey) -> u64 {
    let account = svm.get_account(token_account).unwrap();
    Account::unpack(&account.data).unwrap().amount
}

// Unwraps a successful transaction. On failure, shows the error and the program logs.
fn expect_ok(result: TransactionResult) -> TransactionMetadata {
    result.unwrap_or_else(|failed| {
        let logs = failed.meta.logs.join("\n");
        panic!("{:?}\n{logs}", failed.err)
    })
}

// Alice pays the five recipients 1, 2, 3, 4 and 5 tokens.
// Checks every balance and returns the compute units of the transaction.
fn pay_everyone(batch: bool) -> u64 {
    let mut p = setup(true);
    let recipients = p.recipients.clone();
    let amounts: Vec<u64> = (1..=5).map(|n| n * ONE_TOKEN).collect();
    let result = if batch {
        pay_batch(&mut p, &recipients, amounts.clone())
    } else {
        pay_each(&mut p, &recipients, amounts.clone())
    };
    let meta = expect_ok(result);
    for (recipient, amount) in recipients.iter().zip(amounts) {
        assert_eq!(balance(&p.svm, recipient), amount);
    }
    meta.compute_units_consumed
}

#[test]
fn pay_each_pays_everyone() {
    let units = pay_everyone(false);
    println!("pay_each,  5 recipients: {units} CU");
}

#[test]
fn pay_batch_pays_everyone() {
    let units = pay_everyone(true);
    println!("pay_batch, 5 recipients: {units} CU");
}

fn assert_error(result: TransactionResult, error: impl Into<u32>) {
    let logs = result.unwrap_err().meta.logs.join("\n");
    let number = format!("Error Number: {}.", error.into());
    assert!(logs.contains(&number), "expected {number}\n{logs}");
}

fn assert_logs_contain(result: TransactionResult, text: &str) {
    let logs = result.unwrap_err().meta.logs.join("\n");
    assert!(logs.contains(text), "expected {text:?}\n{logs}");
}

#[test]
fn no_recipients_fails() {
    let mut p = setup(true);
    let result = pay_each(&mut p, &[], vec![]);
    assert_error(result, PayoutError::NoRecipients);
}

#[test]
fn length_mismatch_fails() {
    let mut p = setup(true);
    let recipients = p.recipients.clone();
    let result = pay_each(&mut p, &recipients, vec![ONE_TOKEN; 4]);
    assert_error(result, PayoutError::LengthMismatch);
}

// The old SPL Token program has no batch instruction.
#[test]
fn batch_fails_on_old_token_program() {
    let mut p = setup(false);
    let recipients = p.recipients.clone();
    let result = pay_batch(&mut p, &recipients, vec![ONE_TOKEN; 5]);
    assert_logs_contain(result, "Error: Invalid instruction");
}
