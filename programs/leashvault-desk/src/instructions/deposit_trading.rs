use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};
use crate::{error::DeskError, TradingPolicy, VaultConfig, TRADING_CASH_SEED, TRADING_POLICY_SEED, VAULT_SEED};

#[derive(Accounts)]
pub struct DepositTrading<'info> {
    pub owner: Signer<'info>,

    #[account(
        seeds = [VAULT_SEED, owner.key().as_ref()],
        bump = vault_config.bump,
        has_one = owner @ DeskError::UnauthorizedOwner,
    )]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(
        mut,
        seeds = [TRADING_POLICY_SEED, vault_config.key().as_ref()],
        bump = trading_policy.bump,
    )]
    pub trading_policy: Account<'info, TradingPolicy>,

    #[account(address = trading_policy.cash_mint @ DeskError::InvalidMint)]
    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        token::mint = usdc_mint,
        token::authority = owner,
        token::token_program = token_program,
    )]
    pub owner_usdc: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        seeds = [TRADING_CASH_SEED, vault_config.key().as_ref()],
        bump,
        token::mint = usdc_mint,
        token::token_program = token_program,
    )]
    pub trading_cash: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<DepositTrading>, amount: u64) -> Result<()> {
    require!(amount > 0, DeskError::InvalidAmount);

    let cpi_accounts = TransferChecked {
        from: ctx.accounts.owner_usdc.to_account_info(),
        mint: ctx.accounts.usdc_mint.to_account_info(),
        to: ctx.accounts.trading_cash.to_account_info(),
        authority: ctx.accounts.owner.to_account_info(),
    };
    let cpi_ctx = CpiContext::new(ctx.accounts.token_program.key(), cpi_accounts);
    token_interface::transfer_checked(cpi_ctx, amount, ctx.accounts.usdc_mint.decimals)?;

    // REQ-46/47: the first deposit sets the peak; later deposits raise it by the deposit
    let policy = &mut ctx.accounts.trading_policy;
    policy.peak_value = policy.peak_value.checked_add(amount).ok_or(DeskError::InvalidAmount)?;
    Ok(())
}