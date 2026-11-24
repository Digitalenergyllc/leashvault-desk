pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("7uQcF9aDjLZQncF2nP4rJHh4Be7Pi1wNjuTbqdBQi637");

#[program]
pub mod leashvault_desk {
    use super::*;

    pub fn initialize_desk(ctx: Context<InitializeDesk>) -> Result<()> {
        initialize_desk::handler(ctx)
    }

        pub fn desk_list_stock(
        ctx: Context<DeskListStock>,
        stock_mint: Pubkey,
        treasury: Pubkey,
        price_decimals: u8,
    ) -> Result<()> {
        desk_list_stock::handler(ctx, stock_mint, treasury, price_decimals)
    }

    pub fn desk_set_price(ctx: Context<DeskSetPrice>, price: u64) -> Result<()> {
        desk_set_price::handler(ctx, price)
    }
    pub fn fund_desk_treasury(ctx: Context<FundDeskTreasury>, amount: u64) -> Result<()> {
        fund_desk_treasury::handler(ctx, amount)
    }

}


