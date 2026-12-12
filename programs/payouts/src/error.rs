use anchor_lang::prelude::*;

#[error_code]
pub enum PayoutError {
    #[msg("Pass at least one recipient")]
    NoRecipients,
    #[msg("Pass exactly one amount per recipient")]
    LengthMismatch,
}
