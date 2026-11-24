use anchor_lang::prelude::*;
use crate::{error::DeskError, DeskConfig, DeskTicker, DESK_SEED, DESK_TICKER_SEED};

#[derive(Accounts)]
#[instruction(stock_mint: Pubkey)]
pub struct DeskListStock<'info> {
    #[account(mut)]
    pub desk_admin: Signer<'info>,

    #[account(
        seeds = [DESK_SEED],
        bump = desk_config.bump,
        has_one = desk_admin @ DeskError::UnauthorizedDeskAdmin,
    )]
    pub desk_config: Account<'info, DeskConfig>,

    #[account(
        init,
        payer = desk_admin,
        space = 8 + DeskTicker::INIT_SPACE,
        seeds = [DESK_TICKER_SEED, stock_mint.as_ref()],
        bump,
    )]
    pub desk_ticker: Account<'info, DeskTicker>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<DeskListStock>,
    stock_mint: Pubkey,
    treasury: Pubkey,
    price_decimals: u8,
) -> Result<()> {
    let ticker = &mut ctx.accounts.desk_ticker;
    ticker.desk_admin = ctx.accounts.desk_admin.key();
    ticker.stock_mint = stock_mint;
    ticker.desk_price = 0; // set by desk_set_price (IX-11)
    ticker.price_decimals = price_decimals;
    ticker.treasury = treasury;
    ticker.listed = true;
    ticker.bump = ctx.bumps.desk_ticker;
    Ok(())
}