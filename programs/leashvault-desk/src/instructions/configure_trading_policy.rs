use anchor_lang::prelude::*;
use crate::{
    error::DeskError, DeskConfig, DeskTicker, TradingPolicy, VaultConfig,
    DESK_SEED, TRADING_POLICY_SEED, VAULT_SEED,
};

#[derive(Accounts)]
pub struct ConfigureTradingPolicy<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [VAULT_SEED, owner.key().as_ref()],
        bump = vault_config.bump,
        has_one = owner @ DeskError::UnauthorizedOwner,
    )]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(seeds = [DESK_SEED], bump = desk_config.bump)]
    pub desk_config: Account<'info, DeskConfig>,

    #[account(
        init_if_needed,
        payer = owner,
        space = 8 + TradingPolicy::INIT_SPACE,
        seeds = [TRADING_POLICY_SEED, vault_config.key().as_ref()],
        bump,
    )]
    pub trading_policy: Account<'info, TradingPolicy>,

    pub ticker_1: Option<Account<'info, DeskTicker>>,
    pub ticker_2: Option<Account<'info, DeskTicker>>,
    pub ticker_3: Option<Account<'info, DeskTicker>>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<ConfigureTradingPolicy>,
    per_trade_cap: u64,
    daily_trade_cap: u64,
    minimum_trade_size: u64,
    drawdown_bps: u16,
) -> Result<()> {
    // Limits must make sense (REQ-52): min <= per-trade <= daily, drawdown 0.01%-100%
    require!(
        minimum_trade_size > 0
            && minimum_trade_size <= per_trade_cap
            && per_trade_cap <= daily_trade_cap
            && drawdown_bps > 0
            && drawdown_bps <= 10_000,
        DeskError::InvalidTradingLimits
    );

    // Approved tickers: each must be listed (REQ-33), no duplicates, max 3 (REQ-35)
    let mut tickers = [Pubkey::default(); 3];
    let mut count: usize = 0;
    let provided = [&ctx.accounts.ticker_1, &ctx.accounts.ticker_2, &ctx.accounts.ticker_3];
    for ticker in provided.into_iter().flatten() {
        require!(ticker.listed, DeskError::TickerNotDeskListed);
        require!(!tickers[..count].contains(&ticker.stock_mint), DeskError::DuplicateTicker);
        tickers[count] = ticker.stock_mint;
        count += 1;
    }

    let vault_key = ctx.accounts.vault_config.key();
    let policy = &mut ctx.accounts.trading_policy;

    // First time only: record which vault and which cash token this policy belongs to
    if policy.version == 0 {
        policy.vault = vault_key;
        policy.cash_mint = ctx.accounts.desk_config.usdc_mint;
        policy.bump = ctx.bumps.trading_policy;
    }

    policy.approved_tickers = tickers;
    policy.approved_count = count as u8;
    policy.per_trade_cap = per_trade_cap;
    policy.daily_trade_cap = daily_trade_cap;
    policy.minimum_trade_size = minimum_trade_size;
    policy.drawdown_bps = drawdown_bps;

    // Every update bumps the version (agents on old rules get refused)
    policy.version += 1;
    let new_version = policy.version;
    ctx.accounts.vault_config.trading_policy_version = new_version;
    Ok(())
}