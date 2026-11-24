use anchor_lang::prelude::*;
use crate::{error::DeskError, DeskConfig, DeskTicker, DESK_SEED, DESK_TICKER_SEED};

#[derive(Accounts)]
pub struct DeskSetPrice<'info> {
    pub desk_admin: Signer<'info>,

    #[account(
        seeds = [DESK_SEED],
        bump = desk_config.bump,
        has_one = desk_admin @ DeskError::UnauthorizedDeskAdmin,
    )]
    pub desk_config: Account<'info, DeskConfig>,

    #[account(
        mut,
        seeds = [DESK_TICKER_SEED, desk_ticker.stock_mint.as_ref()],
        bump = desk_ticker.bump,
        constraint = desk_ticker.listed @ DeskError::StockNotListed,
    )]
    pub desk_ticker: Account<'info, DeskTicker>,
}

pub fn handler(ctx: Context<DeskSetPrice>, price: u64) -> Result<()> {
    require!(price > 0, DeskError::InvalidPrice);
    ctx.accounts.desk_ticker.desk_price = price;
    Ok(())
}