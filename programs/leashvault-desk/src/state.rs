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

#[account]
#[derive(InitSpace)]
pub struct VaultConfig {
    pub owner: Pubkey,
    pub is_frozen: bool,
    pub payment_agent: Pubkey,
    pub trading_agent: Pubkey,
    pub payment_policy_version: u64,
    pub trading_policy_version: u64,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct TradingPolicy {
    pub vault: Pubkey,
    pub cash_mint: Pubkey,
    pub approved_tickers: [Pubkey; 3],
    pub approved_count: u8,
    pub per_trade_cap: u64,
    pub daily_trade_cap: u64,
    pub minimum_trade_size: u64,
    pub drawdown_bps: u16,
    pub peak_value: u64,
    pub daily_traded: u64,
    pub day_index: i64,
    pub version: u64,
    pub bump: u8,
}