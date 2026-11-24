use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};
use crate::{error::DeskError, DeskConfig, DeskTicker, DESK_SEED, DESK_TICKER_SEED};

#[derive(Accounts)]
pub struct FundDeskTreasury<'info> {
    pub desk_admin: Signer<'info>,

    #[account(
        seeds = [DESK_SEED],
        bump = desk_config.bump,
        has_one = desk_admin @ DeskError::UnauthorizedDeskAdmin,
        has_one = usdc_mint @ DeskError::InvalidMint,
    )]
    pub desk_config: Account<'info, DeskConfig>,

    #[account(
        seeds = [DESK_TICKER_SEED, desk_ticker.stock_mint.as_ref()],
        bump = desk_ticker.bump,
        has_one = treasury @ DeskError::InvalidTreasuryAccount,
    )]
    pub desk_ticker: Account<'info, DeskTicker>,

    pub usdc_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        token::mint = usdc_mint,
        token::authority = desk_admin,
        token::token_program = token_program,
    )]
    pub admin_source: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = usdc_mint,
        token::authority = desk_ticker,
        token::token_program = token_program,
    )]
    pub treasury: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<FundDeskTreasury>, amount: u64) -> Result<()> {
    require!(amount > 0, DeskError::InvalidAmount);

    let cpi_accounts = TransferChecked {
        from: ctx.accounts.admin_source.to_account_info(),
        mint: ctx.accounts.usdc_mint.to_account_info(),
        to: ctx.accounts.treasury.to_account_info(),
        authority: ctx.accounts.desk_admin.to_account_info(),
    };
    let cpi_ctx = CpiContext::new(ctx.accounts.token_program.key(), cpi_accounts);
    token_interface::transfer_checked(cpi_ctx, amount, ctx.accounts.usdc_mint.decimals)
}