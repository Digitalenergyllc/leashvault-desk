use anchor_lang::prelude::*;

#[error_code]
pub enum DeskError {
    #[msg("Signer is not the desk administrator")]
    UnauthorizedDeskAdmin,
}

