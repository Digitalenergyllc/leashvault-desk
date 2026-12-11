use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount};
use crate::{
    error::DeskError, DeskTicker, TradingPolicy, VaultConfig,
    DESK_TICKER_SEED, TRADING_CASH_SEED, TRADING_POLICY_SEED, VAULT_SEED, VAULT_SHARES_SEED,
};

#[derive(Accounts)]
pub struct CheckRisk<'info> {
    pub caller: Signer<'info>,

    #[account(mut, seeds = [VAULT_SEED, vault_config.owner.as_ref()], bump = vault_config.bump)]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(mut, seeds = [TRADING_POLICY_SEED, vault_config.key().as_ref()], bump = trading_policy.bump)]
    pub trading_policy: Account<'info, TradingPolicy>,

    #[account(seeds = [DESK_TICKER_SEED, stock_mint.key().as_ref()], bump = desk_ticker.bump)]
    pub desk_ticker: Account<'info, DeskTicker>,

    pub stock_mint: InterfaceAccount<'info, Mint>,

    #[account(address = trading_policy.cash_mint @ DeskError::InvalidMint)]
    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(seeds = [TRADING_CASH_SEED, vault_config.key().as_ref()], bump)]
    pub trading_cash: InterfaceAccount<'info, TokenAccount>,

    #[account(seeds = [VAULT_SHARES_SEED, vault_config.key().as_ref(), stock_mint.key().as_ref()], bump)]
    pub vault_shares: InterfaceAccount<'info, TokenAccount>,
}

pub fn handler(ctx: Context<CheckRisk>) -> Result<()> {
    let policy = &ctx.accounts.trading_policy;
    let ticker = &ctx.accounts.desk_ticker;

    // MVP: one stock per vault, so this ticker prices everything held
    require!(
        policy.approved_count == 1 && policy.approved_tickers[0] == ticker.stock_mint,
        DeskError::TickerNotApproved
    );

    // Value = cash + shares x desk price (same math as execute_buy)
    let cash = ctx.accounts.trading_cash.amount;
    let shares = ctx.accounts.vault_shares.amount;
    let share_value = (shares as u128)
        .checked_mul(ticker.desk_price as u128)
        .and_then(|v| v.checked_mul(10u128.pow(ctx.accounts.usdc_mint.decimals as u32)))
        .ok_or(DeskError::InvalidAmount)?
        / 10u128.pow(ticker.price_decimals as u32);
    let value = (cash as u128).checked_add(share_value).ok_or(DeskError::InvalidAmount)?;

    // Floor = peak x (1 - drawdown). 2000 bps -> floor is 80% of peak
    let peak = policy.peak_value as u128;
    let floor = peak * (10_000 - policy.drawdown_bps as u128) / 10_000;
    msg!("value {} peak {} floor {}", value, peak, floor);

    if value < floor {
        ctx.accounts.vault_config.is_frozen = true; // agent stops; owner keeps access
        msg!("drawdown breached: vault frozen");
    } else if value > peak {
        ctx.accounts.trading_policy.peak_value =
            u64::try_from(value).map_err(|_| DeskError::InvalidAmount)?;
    }
    Ok(())
}