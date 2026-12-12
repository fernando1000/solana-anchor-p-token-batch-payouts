use anchor_lang::{
    prelude::*,
    solana_program::{
        instruction::{AccountMeta, Instruction},
        program::invoke,
    },
};
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::error::PayoutError;

// p-token's batch instruction, and the TransferChecked instructions inside it.
const BATCH: u8 = 255;
const TRANSFER_CHECKED: u8 = 12;
const TRANSFER_CHECKED_ACCOUNTS: u8 = 4;
// One byte for the instruction, eight for the amount, one for the decimals.
const TRANSFER_CHECKED_DATA_LEN: u8 = 10;

#[derive(Accounts)]
pub struct PayBatch<'info> {
    pub payer: Signer<'info>,
    pub mint: Account<'info, Mint>,
    #[account(mut, token::mint = mint, token::authority = payer)]
    pub source: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

pub fn handle_pay_batch<'info>(
    ctx: Context<'info, PayBatch<'info>>,
    amounts: Vec<u64>,
) -> Result<()> {
    let recipients = ctx.remaining_accounts;
    require!(!recipients.is_empty(), PayoutError::NoRecipients);
    require!(
        recipients.len() == amounts.len(),
        PayoutError::LengthMismatch
    );

    let accounts = &ctx.accounts;
    let mut data = vec![BATCH];
    for amount in amounts {
        data.extend([TRANSFER_CHECKED_ACCOUNTS, TRANSFER_CHECKED_DATA_LEN]);
        data.push(TRANSFER_CHECKED);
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

    let mut account_infos = vec![
        accounts.source.to_account_info(),
        accounts.mint.to_account_info(),
        accounts.payer.to_account_info(),
    ];
    account_infos.extend_from_slice(recipients);

    let instruction = Instruction {
        program_id: accounts.token_program.key(),
        accounts: metas,
        data,
    };
    invoke(&instruction, &account_infos)?;
    Ok(())
}
