use anchor_lang::prelude::*;

#[error_code]
pub enum DeskError {
    #[msg("Signer is not the desk administrator")]
    UnauthorizedDeskAdmin,
    #[msg("Stock is not listed on the desk")]
    StockNotListed,
    #[msg("Desk price must be greater than zero")]
    InvalidPrice,
    #[msg("Treasury account does not match the listed treasury")]
    InvalidTreasuryAccount,
    #[msg("Amount must be greater than zero")]
    InvalidAmount,
    #[msg("Mint does not match the desk's mock USDC")]
    InvalidMint,
    #[msg("Stock mint must be a Token-2022 mint controlled by the desk")]
    InvalidStockMint,
        #[msg("Signer is not the vault owner")]
    UnauthorizedOwner,
    #[msg("Ticker is not listed on the desk")]
    TickerNotDeskListed,
    #[msg("Same ticker approved more than once")]
    DuplicateTicker,
    #[msg("Invalid trading limits")]
    InvalidTradingLimits,
        #[msg("Invalid agent address")]
    InvalidAgent,
        #[msg("Vault is frozen")]
    VaultFrozen,
    #[msg("Signer is not the vault's trading agent")]
    WrongAgent,
    #[msg("Policy version mismatch")]
    PolicyVersionMismatch,
    #[msg("Ticker not approved by the owner")]
    TickerNotApproved,
    #[msg("Trade below the minimum size")]
    TradeBelowMinimum,
    #[msg("Trade exceeds the per-trade cap")]
    TradeExceedsCap,
    #[msg("Trade exceeds the daily cap")]
    DailyTradeCapExceeded,
}

