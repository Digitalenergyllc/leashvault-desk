use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount};
use crate::{error::DeskError, DeskConfig, DeskTicker, DESK_SEED, DESK_TICKER_SEED};

#[derive(Accounts)]
pub struct DeskListStock<'info> {
    #[account(mut)]
    pub desk_admin: Signer<'info>,

    #[account(
        seeds = [DESK_SEED],
        bump = desk_config.bump,
        has_one = desk_admin @ DeskError::UnauthorizedDeskAdmin,
    )]
    pub desk_config: Account<'info, DeskConfig>,

    pub stock_mint: InterfaceAccount<'info, Mint>,

    pub treasury: InterfaceAccount<'info, TokenAccount>,

    #[account(
        init,
        payer = desk_admin,
        space = 8 + DeskTicker::INIT_SPACE,
        seeds = [DESK_TICKER_SEED, stock_mint.key().as_ref()],
        bump,
    )]
    pub desk_ticker: Account<'info, DeskTicker>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<DeskListStock>, price_decimals: u8) -> Result<()> {
    let ticker_key = ctx.accounts.desk_ticker.key();

    // Stock mint: Token-2022, and the ticker PDA must be able to mint shares
    let mint = &ctx.accounts.stock_mint;
    require_keys_eq!(*mint.to_account_info().owner, anchor_spl::token_2022::ID, DeskError::InvalidStockMint);
    let mint_authority: Option<Pubkey> = mint.mint_authority.into();
    require!(mint_authority == Some(ticker_key), DeskError::InvalidStockMint);

    // Treasury: holds the desk's USDC and is owned by the ticker PDA
    let treasury = &ctx.accounts.treasury;
    require_keys_eq!(treasury.mint, ctx.accounts.desk_config.usdc_mint, DeskError::InvalidTreasuryAccount);
    require_keys_eq!(treasury.owner, ticker_key, DeskError::InvalidTreasuryAccount);

    let ticker = &mut ctx.accounts.desk_ticker;
    ticker.desk_admin = ctx.accounts.desk_admin.key();
    ticker.stock_mint = mint.key();
    ticker.desk_price = 0; // set by desk_set_price (IX-11)
    ticker.price_decimals = price_decimals;
    ticker.treasury = treasury.key();
    ticker.listed = true;
    ticker.bump = ctx.bumps.desk_ticker;
    Ok(())
}