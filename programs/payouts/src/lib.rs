pub mod error;
pub mod instructions;

use anchor_lang::prelude::*;

pub use instructions::*;

declare_id!("BA3XgkSgxgXEcz98dv6hLAWrbCuqhegqRKZwxq7CV1cJ");

#[program]
pub mod payouts {
    use super::*;

    pub fn pay_each<'info>(ctx: Context<'info, PayEach<'info>>, amounts: Vec<u64>) -> Result<()> {
        crate::instructions::pay_each::handle_pay_each(ctx, amounts)
    }

    pub fn pay_batch<'info>(ctx: Context<'info, PayBatch<'info>>, amounts: Vec<u64>) -> Result<()> {
        crate::instructions::pay_batch::handle_pay_batch(ctx, amounts)
    }
}
