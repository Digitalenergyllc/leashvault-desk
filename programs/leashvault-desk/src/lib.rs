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

    pub fn desk_list_stock(ctx: Context<DeskListStock>, price_decimals: u8) -> Result<()> {
        desk_list_stock::handler(ctx, price_decimals)
    }

    pub fn desk_set_price(ctx: Context<DeskSetPrice>, price: u64) -> Result<()> {
        desk_set_price::handler(ctx, price)
    }

    pub fn fund_desk_treasury(ctx: Context<FundDeskTreasury>, amount: u64) -> Result<()> {
        fund_desk_treasury::handler(ctx, amount)
    }
        pub fn configure_trading_policy(
        ctx: Context<ConfigureTradingPolicy>,
        per_trade_cap: u64,
        daily_trade_cap: u64,
        minimum_trade_size: u64,
        drawdown_bps: u16,
    ) -> Result<()> {
        configure_trading_policy::handler(ctx, per_trade_cap, daily_trade_cap, minimum_trade_size, drawdown_bps)
    }
        pub fn initialize_vault(ctx: Context<InitializeVault>) -> Result<()> {
        initialize_vault::handler(ctx)
    }
        pub fn set_trading_agent(ctx: Context<SetTradingAgent>, agent: Pubkey) -> Result<()> {
        set_trading_agent::handler(ctx, agent)
    }    
        pub fn deposit_trading(ctx: Context<DepositTrading>, amount: u64) -> Result<()> {
        deposit_trading::handler(ctx, amount)
    }
        pub fn execute_buy(ctx: Context<ExecuteBuy>, shares: u64, expected_policy_version: u64) -> Result<()> {
        execute_buy::handler(ctx, shares, expected_policy_version)
    }
        pub fn check_risk(ctx: Context<CheckRisk>) -> Result<()> {
        check_risk::handler(ctx)
    }
        pub fn withdraw_trading(ctx: Context<WithdrawTrading>, amount: u64) -> Result<()> {
        withdraw_trading::handler(ctx, amount)
    }
}
