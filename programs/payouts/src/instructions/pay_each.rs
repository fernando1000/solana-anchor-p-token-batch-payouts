use anchor_lang::prelude::*;
use anchor_spl::token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked};

use crate::error::PayoutError;

#[derive(Accounts)]
pub struct PayEach<'info> {
    pub payer: Signer<'info>,
    pub mint: Account<'info, Mint>,
    #[account(mut, token::mint = mint, token::authority = payer)]
    pub source: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

// The recipients' token accounts come in remaining_accounts, in the same order as the amounts.
pub fn handle_pay_each<'info>(
    ctx: Context<'info, PayEach<'info>>,
    amounts: Vec<u64>,
) -> Result<()> {
    let recipients = ctx.remaining_accounts;
    require!(!recipients.is_empty(), PayoutError::NoRecipients);
    require!(
        recipients.len() == amounts.len(),
        PayoutError::LengthMismatch
    );

    let accounts = &ctx.accounts;
    for (destination, amount) in recipients.iter().zip(amounts) {
        let cpi_accounts = TransferChecked {
            from: accounts.source.to_account_info(),
            mint: accounts.mint.to_account_info(),
            to: destination.clone(),
            authority: accounts.payer.to_account_info(),
        };
        let cpi_ctx = CpiContext::new(accounts.token_program.key(), cpi_accounts);
        transfer_checked(cpi_ctx, amount, accounts.mint.decimals)?;
    }
    Ok(())
}
