use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, MintTo, TokenAccount, TokenInterface, TransferChecked};
use crate::{
    error::DeskError, DeskTicker, TradingPolicy, VaultConfig,
    DESK_TICKER_SEED, TRADING_CASH_SEED, TRADING_POLICY_SEED, VAULT_SEED, VAULT_SHARES_SEED,
};

#[derive(Accounts)]
pub struct ExecuteBuy<'info> {
    #[account(mut)]
    pub trading_agent: Signer<'info>,

    #[account(
        seeds = [VAULT_SEED, vault_config.owner.as_ref()],
        bump = vault_config.bump,
        has_one = trading_agent @ DeskError::WrongAgent,
    )]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(
        mut,
        seeds = [TRADING_POLICY_SEED, vault_config.key().as_ref()],
        bump = trading_policy.bump,
    )]
    pub trading_policy: Account<'info, TradingPolicy>,

    #[account(
        seeds = [DESK_TICKER_SEED, stock_mint.key().as_ref()],
        bump = desk_ticker.bump,
        has_one = treasury @ DeskError::InvalidTreasuryAccount,
    )]
    pub desk_ticker: Account<'info, DeskTicker>,

    #[account(mut)]
    pub stock_mint: InterfaceAccount<'info, Mint>,

    #[account(address = trading_policy.cash_mint @ DeskError::InvalidMint)]
    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(mut, seeds = [TRADING_CASH_SEED, vault_config.key().as_ref()], bump)]
    pub trading_cash: InterfaceAccount<'info, TokenAccount>,

    #[account(mut)]
    pub treasury: InterfaceAccount<'info, TokenAccount>,

    #[account(
        init_if_needed,
        payer = trading_agent,
        seeds = [VAULT_SHARES_SEED, vault_config.key().as_ref(), stock_mint.key().as_ref()],
        bump,
        token::mint = stock_mint,
        token::authority = vault_config,
        token::token_program = token_program,
    )]
    pub vault_shares: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<ExecuteBuy>, shares: u64, expected_policy_version: u64) -> Result<()> {
    // Copy what we need, so later borrows stay simple
    let policy = &ctx.accounts.trading_policy;
    let ticker = &ctx.accounts.desk_ticker;
    let (price, price_decimals, ticker_bump) = (ticker.desk_price, ticker.price_decimals, ticker.bump);
    let usdc_decimals = ctx.accounts.usdc_mint.decimals;

    // The leash
    require!(!ctx.accounts.vault_config.is_frozen, DeskError::VaultFrozen);                           // RULE-02
    require!(expected_policy_version == policy.version, DeskError::PolicyVersionMismatch);            // REQ-37
    let approved = &policy.approved_tickers[..policy.approved_count as usize];
    require!(ticker.listed && approved.contains(&ticker.stock_mint), DeskError::TickerNotApproved);   // REQ-38
    require!(price > 0 && shares > 0, DeskError::InvalidAmount);

    // Cost in USDC base units = shares x price x 10^usdc_decimals / 10^price_decimals
    let cost_wide = (shares as u128)
        .checked_mul(price as u128)
        .and_then(|v| v.checked_mul(10u128.pow(usdc_decimals as u32)))
        .ok_or(DeskError::InvalidAmount)?
        / 10u128.pow(price_decimals as u32);
    let cost = u64::try_from(cost_wide).map_err(|_| DeskError::InvalidAmount)?;

    require!(cost >= policy.minimum_trade_size, DeskError::TradeBelowMinimum);   // REQ-39
    require!(cost <= policy.per_trade_cap, DeskError::TradeExceedsCap);          // REQ-40

    // Daily cap, counted per UTC day (REQ-41)
    let today = Clock::get()?.unix_timestamp / 86_400;
    let traded_today = if policy.day_index == today { policy.daily_traded } else { 0 };
    let new_daily = traded_today.checked_add(cost).ok_or(DeskError::InvalidAmount)?;
    require!(new_daily <= policy.daily_trade_cap, DeskError::DailyTradeCapExceeded);

    // 1) Cash: vault -> treasury, signed by the VAULT PDA
    let owner = ctx.accounts.vault_config.owner;
    let vault_bump = [ctx.accounts.vault_config.bump];
    let vault_seeds: &[&[u8]] = &[VAULT_SEED, owner.as_ref(), &vault_bump];
    token_interface::transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.trading_cash.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.treasury.to_account_info(),
                authority: ctx.accounts.vault_config.to_account_info(),
            },
            &[vault_seeds],
        ),
        cost,
        usdc_decimals,
    )?;

    // 2) Shares: minted to the vault, signed by the TICKER PDA (REQ-42)
    let stock_key = ctx.accounts.stock_mint.key();
    let ticker_bump_arr = [ticker_bump];
    let ticker_seeds: &[&[u8]] = &[DESK_TICKER_SEED, stock_key.as_ref(), &ticker_bump_arr];
    token_interface::mint_to(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            MintTo {
                mint: ctx.accounts.stock_mint.to_account_info(),
                to: ctx.accounts.vault_shares.to_account_info(),
                authority: ctx.accounts.desk_ticker.to_account_info(),
            },
            &[ticker_seeds],
        ),
        shares,
    )?;

    // Record today's trading total
    let policy = &mut ctx.accounts.trading_policy;
    policy.day_index = today;
    policy.daily_traded = new_daily;
    Ok(())
}