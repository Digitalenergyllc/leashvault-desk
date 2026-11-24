use anchor_lang::prelude::*;

#[error_code]
pub enum DeskError {
    #[msg("Signer is not the desk administrator")]
    UnauthorizedDeskAdmin,
    #[msg("Stock is not listed on the desk")]
    StockNotListed,
    #[msg("Desk price must be greater than zero")]
    InvalidPrice,
}

