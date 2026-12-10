use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use crate::{error::DeskError, DeskConfig, VaultConfig, DESK_SEED, TRADING_CASH_SEED, VAULT_SEED};

#[derive(Accounts)]
pub struct InitializeVault<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        init,
        payer = owner,
        space = 8 + VaultConfig::INIT_SPACE,
        seeds = [VAULT_SEED, owner.key().as_ref()],
        bump,
    )]
    pub vault_config: Account<'info, VaultConfig>,

    #[account(seeds = [DESK_SEED], bump = desk_config.bump)]
    pub desk_config: Account<'info, DeskConfig>,

    #[account(address = desk_config.usdc_mint @ DeskError::InvalidMint)]
    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(
        init,
        payer = owner,
        seeds = [TRADING_CASH_SEED, vault_config.key().as_ref()],
        bump,
        token::mint = usdc_mint,
        token::authority = vault_config,
        token::token_program = token_program,
    )]
    pub trading_cash: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<InitializeVault>) -> Result<()> {
    let vault = &mut ctx.accounts.vault_config;
    vault.owner = ctx.accounts.owner.key();
    vault.is_frozen = false;
    vault.payment_agent = Pubkey::default();
    vault.trading_agent = Pubkey::default();
    vault.payment_policy_version = 0;
    vault.trading_policy_version = 0;
    vault.bump = ctx.bumps.vault_config;
    Ok(())
}