pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("AF8sqtkxVPJUmy48d8XSGNX8imYoBkypk5Jes98LYL9v");

#[program]
pub mod leashvault_desk {
    use super::*;

    pub fn initialize_desk(ctx: Context<InitializeDesk>) -> Result<()> {
        initialize_desk::handler(ctx)
    }
}
