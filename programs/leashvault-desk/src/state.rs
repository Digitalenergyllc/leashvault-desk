use anchor_lang::prelude::*;

#[account]
#[derive(InitSpace)]
pub struct DeskConfig {
    pub desk_admin: Pubkey,     
    pub usdc_mint: Pubkey,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct DeskTicker {
    pub desk_admin: Pubkey,
    pub stock_mint: Pubkey,
    pub desk_price: u64,
    pub price_decimals: u8,
    pub treasury: Pubkey,
    pub usdc_mint: Pubkey,
    pub listed: bool,
    pub bump: u8,
}
