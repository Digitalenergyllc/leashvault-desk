use anchor_lang::prelude::*;
use crate::{error::DeskError, VaultConfig, VAULT_SEED};

#[derive(Accounts)]
pub struct SetTradingAgent<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [VAULT_SEED, owner.key().as_ref()],
        bump = vault_config.bump,
        has_one = owner @ DeskError::UnauthorizedOwner,
    )]
    pub vault_config: Account<'info, VaultConfig>,
}

pub fn handler(ctx: Context<SetTradingAgent>, agent: Pubkey) -> Result<()> {
    require_keys_neq!(agent, Pubkey::default(), DeskError::InvalidAgent);
    ctx.accounts.vault_config.trading_agent = agent;
    Ok(())
}