use anchor_lang::prelude::*;

#[account]
#[derive(InitSpace)]
pub struct DeskConfig {
    pub desk_admin: Pubkey,
    pub bump: u8,
}
