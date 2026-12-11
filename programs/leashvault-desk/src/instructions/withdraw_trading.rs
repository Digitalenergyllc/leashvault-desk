use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};
use crate::{error::DeskError, TradingPolicy, VaultConfig, TRADING_CASH_SEED, TRADING_POLICY_SEED, VAULT_SEED};

#[derive(Accounts)]
pub struct WithdrawTrading<'info> {
    pub owner: Signer<'info>,

    #[account(
        seeds = [VAULT_SEED, owner.key().as_ref()],
        bump = vault_config.bump,
        has_one = owner @ DeskError::UnauthorizedOwner,
    )]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(mut, seeds = [TRADING_POLICY_SEED, vault_config.key().as_ref()], bump = trading_policy.bump)]
    pub trading_policy: Account<'info, TradingPolicy>,

    #[account(address = trading_policy.cash_mint @ DeskError::InvalidMint)]
    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(mut, token::mint = usdc_mint, token::authority = owner, token::token_program = token_program)]
    pub owner_usdc: InterfaceAccount<'info, TokenAccount>,

    #[account(mut, seeds = [TRADING_CASH_SEED, vault_config.key().as_ref()], bump)]
    pub trading_cash: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<WithdrawTrading>, amount: u64) -> Result<()> {
    // No frozen check on purpose: the freeze stops the agent, never the owner
    require!(amount > 0 && amount <= ctx.accounts.trading_cash.amount, DeskError::InvalidAmount);

    // Cash: vault -> owner, signed by the VAULT PDA
    let owner = ctx.accounts.owner.key();
    let bump = [ctx.accounts.vault_config.bump];
    let vault_seeds: &[&[u8]] = &[VAULT_SEED, owner.as_ref(), &bump];
    token_interface::transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.trading_cash.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.owner_usdc.to_account_info(),
                authority: ctx.accounts.vault_config.to_account_info(),
            },
            &[vault_seeds],
        ),
        amount,
        ctx.accounts.usdc_mint.decimals,
    )?;

    // Money leaving isn't a loss: lower the peak by what was withdrawn
    let policy = &mut ctx.accounts.trading_policy;
    policy.peak_value = policy.peak_value.saturating_sub(amount);
    Ok(())
}