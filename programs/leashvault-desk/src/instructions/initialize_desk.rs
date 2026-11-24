use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;
use crate::{DeskConfig, DESK_SEED};

#[derive(Accounts)]
pub struct InitializeDesk<'info> {
    #[account(mut)]
    pub desk_admin: Signer<'info>,

    #[account(
        init,
        payer = desk_admin,
        space = 8 + DeskConfig::INIT_SPACE,
        seeds = [DESK_SEED],
        bump,
    )]
    pub desk_config: Account<'info, DeskConfig>,

    pub usdc_mint: InterfaceAccount<'info, Mint>,
    
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<InitializeDesk>) -> Result<()> {
    let desk = &mut ctx.accounts.desk_config;
    desk.desk_admin = ctx.accounts.desk_admin.key();
    desk.bump = ctx.bumps.desk_config;
    desk.usdc_mint = ctx.accounts.usdc_mint.key();
    Ok(())
}
