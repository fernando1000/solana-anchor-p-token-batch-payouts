use {
    agave_feature_set::replace_spl_token_with_p_token,
    anchor_lang::{
        prelude::Pubkey,
        solana_program::{instruction::Instruction, program_pack::Pack, system_instruction},
    },
    anchor_spl::token::spl_token::{
        self,
        instruction::{initialize_account3, initialize_mint2, mint_to, transfer, transfer_checked},
        state::{Account, Mint},
    },
    litesvm::{types::TransactionResult, LiteSVM},
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

const DECIMALS: u8 = 6;
const AMOUNT: u64 = 1_000_000;

// Sends the instructions in one transaction. The first signer pays the fee.
fn send(svm: &mut LiteSVM, ixs: &[Instruction], signers: &[&Keypair]) -> TransactionResult {
    svm.expire_blockhash();
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&signers[0].pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    svm.send_transaction(tx)
}

// A new account owned by the token program, with room for T (a Mint or a token Account).
fn create_account<T: Pack>(svm: &LiteSVM, payer: &Keypair, account: &Keypair) -> Instruction {
    let lamports = svm.minimum_balance_for_rent_exemption(T::LEN);
    system_instruction::create_account(
        &payer.pubkey(),
        &account.pubkey(),
        lamports,
        T::LEN as u64,
        &spl_token::ID,
    )
}

struct Tokens {
    owner: Keypair,
    mint: Pubkey,
    source: Pubkey,
    destination: Pubkey,
}

// A mint, two token accounts of the same owner, and some tokens in the first one.
fn create_tokens(svm: &mut LiteSVM) -> Tokens {
    let owner = Keypair::new();
    svm.airdrop(&owner.pubkey(), 1_000_000_000).unwrap();
    let (mint, source, destination) = (Keypair::new(), Keypair::new(), Keypair::new());
    let id = &spl_token::ID;
    let ixs = [
        create_account::<Mint>(svm, &owner, &mint),
        initialize_mint2(id, &mint.pubkey(), &owner.pubkey(), None, DECIMALS).unwrap(),
        create_account::<Account>(svm, &owner, &source),
        initialize_account3(id, &source.pubkey(), &mint.pubkey(), &owner.pubkey()).unwrap(),
        create_account::<Account>(svm, &owner, &destination),
        initialize_account3(id, &destination.pubkey(), &mint.pubkey(), &owner.pubkey()).unwrap(),
        mint_to(
            id,
            &mint.pubkey(),
            &source.pubkey(),
            &owner.pubkey(),
            &[],
            10 * AMOUNT,
        )
        .unwrap(),
    ];
    send(svm, &ixs, &[&owner, &mint, &source, &destination]).unwrap();
    Tokens {
        owner,
        mint: mint.pubkey(),
        source: source.pubkey(),
        destination: destination.pubkey(),
    }
}

// A fresh VM. With p_token off, the token program address runs the old SPL Token code.
fn svm(p_token: bool) -> LiteSVM {
    let mut features = LiteSVM::mainnet_feature_set();
    if !p_token {
        features.deactivate(&replace_spl_token_with_p_token::id());
    }
    // new() already loaded the programs: load them again, under our features.
    LiteSVM::new()
        .with_feature_set(features)
        .with_default_programs()
}

// Sends one instruction and returns the compute units it consumed.
fn measure(svm: &mut LiteSVM, payer: &Keypair, ix: Instruction) -> u64 {
    send(svm, &[ix], &[payer]).unwrap().compute_units_consumed
}

// One transfer in a fresh VM, so both programs start from the same state.
fn cost(p_token: bool, checked: bool) -> u64 {
    let mut svm = svm(p_token);
    let t = create_tokens(&mut svm);
    let owner = t.owner.pubkey();
    let id = &spl_token::ID;
    let ix = if checked {
        transfer_checked(
            id,
            &t.source,
            &t.mint,
            &t.destination,
            &owner,
            &[],
            AMOUNT,
            DECIMALS,
        )
    } else {
        transfer(id, &t.source, &t.destination, &owner, &[], AMOUNT)
    };
    measure(&mut svm, &t.owner, ix.unwrap())
}

#[test]
fn transfer_cost() {
    println!(
        "{:<16} {:>10} {:>8} {:>7}",
        "instruction", "SPL Token", "p-token", "saved"
    );
    for (name, checked) in [("Transfer", false), ("TransferChecked", true)] {
        let old = cost(false, checked);
        let new = cost(true, checked);
        let saved = 100.0 * (old - new) as f64 / old as f64;
        println!("{name:<16} {old:>10} {new:>8} {saved:>6.1}%");
        assert!(new < old);
    }
}
