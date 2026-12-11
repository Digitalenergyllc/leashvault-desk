# LeashVault Desk

**An AI trading agent on an on-chain leash.** An owner funds a vault and lets an AI agent buy tokenized mock stocks, but only inside rules the Solana program enforces: per-trade and daily caps, an approved-stock list, a policy version check, and a drawdown freeze on the vault's marked value. The agent's own code is never trusted. The owner never loses access to their money.

Turbin3 Q4 2026 Builders capstone.

## Devnet deployment

| | |
|---|---|
| **Program ID** | `7uQcF9aDjLZQncF2nP4rJHh4Be7Pi1wNjuTbqdBQi637` |
| **Cluster** | Solana devnet |
| **Explorer** | [View program](https://explorer.solana.com/address/7uQcF9aDjLZQncF2nP4rJHh4Be7Pi1wNjuTbqdBQi637?cluster=devnet) |
| **Framework** | Anchor 1.2.2, Solana 4.1.2, Token-2022 |

### Tests passing on devnet

![Devnet tests passing](docs/devnet-tests-passing.png)

11 tests run the full scenario as real devnet transactions against the deployed program, printing an Explorer link for each one. A further 39 tests run locally on LiteSVM.

---

## The problem

AI agents are starting to trade with real money. Giving an agent a wallet today usually means giving it everything: one bad prompt, one bug, or one compromised key, and it can spend the whole balance.

## The solution

LeashVault separates **who owns the money** from **who may trade it**, and puts the rules between them on-chain:

- The vault's cash sits in a program-owned address (a PDA) that nobody holds a private key for.
- The agent can do exactly one thing, `execute_buy`, and only when every rule passes.
- A drawdown check freezes the vault when its value falls too far below its peak. The freeze stops the agent; the owner can still withdraw.

## Architecture

### Roles and instructions

```mermaid
flowchart LR
    Admin([Desk admin])
    Owner([Owner])
    Agent([Trading agent])
    Keeper([Anyone / keeper])

    subgraph Program["LeashVault program"]
        D1[initialize_desk]
        D2[desk_list_stock]
        D3[desk_set_price]
        D4[fund_desk_treasury]
        V1[initialize_vault]
        V2[set_trading_agent]
        V3[configure_trading_policy]
        V4[deposit_trading]
        V5[withdraw_trading]
        T1[execute_buy]
        R1[check_risk]
    end

    Admin --> D1 & D2 & D3 & D4
    Owner --> V1 & V2 & V3 & V4 & V5
    Agent --> T1
    Keeper --> R1
```

### Accounts (all PDAs)

```mermaid
flowchart TB
    Desk["DeskConfig<br/>seeds: 'desk'"]
    Ticker["DeskTicker<br/>seeds: 'desk_ticker', stock_mint<br/>(stock mint authority)"]
    Treasury[("Treasury<br/>USDC, owned by ticker")]
    Vault["VaultConfig<br/>seeds: 'vault', owner"]
    Policy["TradingPolicy<br/>seeds: 'trading_policy', vault"]
    Cash[("Trading cash<br/>seeds: 'trading_cash', vault")]
    Shares[("Vault shares<br/>seeds: 'vault_shares', vault, stock_mint")]

    Desk --> Ticker --> Treasury
    Vault --> Policy
    Vault -- authority --> Cash
    Vault -- authority --> Shares
    Policy -. approved tickers .-> Ticker
```

| Account | Seeds | Holds |
|---|---|---|
| `DeskConfig` | `"desk"` | Desk admin, mock USDC mint (one per program) |
| `DeskTicker` | `"desk_ticker"`, stock mint | Price, price decimals, treasury, listed flag; mint authority of the stock |
| `VaultConfig` | `"vault"`, owner | Owner, trading agent, `is_frozen`, policy version |
| `TradingPolicy` | `"trading_policy"`, vault | Per-trade cap, daily cap, minimum size, approved tickers, drawdown (bps), peak value, today's total, version |
| Trading cash | `"trading_cash"`, vault | The vault's USDC; authority is the `VaultConfig` PDA |
| Vault shares | `"vault_shares"`, vault, stock mint | The vault's shares; authority is the `VaultConfig` PDA |

### A trade, step by step

```mermaid
sequenceDiagram
    participant A as Trading agent
    participant P as LeashVault program
    participant T as Token-2022

    A->>P: execute_buy(shares, expected_policy_version)
    P->>P: Not frozen? Version matches? Ticker approved?
    P->>P: cost = shares x price; within min, per-trade and daily caps?
    P->>T: transfer_checked cash -> treasury (signed by vault PDA)
    P->>T: mint_to shares -> vault (signed by ticker PDA)
    P->>P: record today's total
    Note over P,T: Both transfers are one transaction: all or nothing
```

## Instructions

| Instruction | Signer | Checks / effect |
|---|---|---|
| `initialize_desk` | Admin | One-time; records admin and mock USDC mint |
| `desk_list_stock` | Admin | Mint is Token-2022 and controlled by the ticker PDA; treasury is USDC owned by the ticker |
| `desk_set_price` | Admin | Stock listed; price > 0 |
| `fund_desk_treasury` | Admin | Correct treasury and mint |
| `initialize_vault` | Owner | One vault per owner; creates the trading cash account |
| `set_trading_agent` | Owner | Owner only; agent is not the default key |
| `configure_trading_policy` | Owner | min ≤ per-trade ≤ daily; 0 < drawdown ≤ 100%; tickers listed, no duplicates; bumps version |
| `deposit_trading` | Owner | Amount > 0; raises the peak |
| `execute_buy` | Agent | Not frozen; version matches; ticker approved; min / per-trade / daily caps; cash out and shares in, atomically |
| `check_risk` | Anyone | Values the vault; raises the peak, or freezes below the drawdown floor |
| `withdraw_trading` | Owner | Allowed while frozen; lowers the peak by the amount withdrawn |

## Risk model

Units: mock USDC has 6 decimals, shares have 0, prices have 2 (`25000` = $250.00).

```
cost  = shares × price × 10^usdc_decimals / 10^price_decimals
value = trading cash + shares × desk price
floor = peak × (10000 − drawdown_bps) / 10000
```

- Deposits raise the peak; withdrawals lower it (money leaving is not a loss).
- `check_risk` raises the peak when value is above it, and sets `is_frozen` when value is below the floor.
- All math is `u128` with checked operations; overflow is an error, not a wrong number.

**Example (the demo scenario):** deposit $1,000 → buy 2 shares at $250 → price rises to $300, peak becomes $1,100, floor $880 → price falls to $100, value $700 < $880 → vault frozen.

## Tests

### Local (LiteSVM, Rust): 39 tests

```bash
anchor build      # rebuild the .so the tests load
cargo test
cargo test demo_story -- --nocapture   # narrated end-to-end scenario
```

| Area | Tests |
|---|---|
| Desk setup and listing | `req59_initialize_desk_records_admin`, `req59_second_initialize_is_rejected`, `req30_admin_can_list_stock`, `req60_non_admin_cannot_list_stock`, `listing_rejects_treasury_with_wrong_mint`, `listing_rejects_mint_not_controlled_by_desk`, `listing_rejects_treasury_not_owned_by_ticker` |
| Pricing and treasury | `req31_admin_sets_price`, `req61_zero_price_rejected`, `req60_non_admin_cannot_set_price`, `req32_admin_funds_treasury`, `req60_non_admin_cannot_fund_treasury`, `zero_amount_funding_rejected` |
| Vault and agent | `req01_initialize_vault_records_owner`, `req02_second_vault_for_same_owner_rejected`, `req03_owner_sets_trading_agent`, `req03_non_owner_cannot_set_agent` |
| Trading policy | `req34_owner_configures_policy_and_version_bumps`, `req52_invalid_limits_rejected`, `req33_unlisted_ticker_rejected`, `duplicate_ticker_rejected`, `non_owner_cannot_configure_policy` |
| Deposits and withdrawals | `req46_first_deposit_sets_peak`, `req47_later_deposit_raises_peak`, `non_owner_cannot_deposit_into_vault`, `zero_deposit_rejected`, `owner_withdraws_cash_and_peak_drops`, `non_owner_cannot_withdraw`, `owner_can_withdraw_from_frozen_vault` |
| Trading (`execute_buy`) | `req42_agent_buys_shares`, `wrong_agent_cannot_buy`, `req37_stale_policy_version_rejected`, `req40_trade_over_per_trade_cap_rejected`, `req41_daily_cap_enforced` |
| Risk (`check_risk`) | `risk_price_rise_raises_peak`, `risk_dip_to_floor_does_not_freeze`, `risk_drawdown_breach_freezes_vault`, `frozen_vault_refuses_agent_buy` |
| End to end | `demo_story` |

Every refusal test also checks that no funds moved.

### Devnet (TypeScript): 11 tests

`tests/devnet.ts` runs the same scenario against the deployed program. The desk is created on the first run and reused after; each run creates a fresh stock, owner, vault and agent, so it can be re-run at any time.

```bash
yarn install
ANCHOR_PROVIDER_URL=<devnet RPC URL> ANCHOR_WALLET=<path to deploy wallet> yarn devnet
```

The wallet must be the one that created the desk (it is the desk admin and the mock USDC mint authority).

## Known limitations

- One stock per vault: `check_risk` prices the vault with a single ticker.
- Prices come from the desk admin, not an oracle. This is the main trust assumption.
- `check_risk` is called by a keeper; it does not run automatically after each trade.
- Buy side only: no sell, no owner unfreeze, no trade-reason field.
- The payment side of the original merged design (AgentVault) is not implemented.

## Future work

- **Pay side (from the original AgentVault design):** let the agent pay approved service providers from the vault under per-payment and daily caps. First target: [agents.rpc.digital-energy.io](https://agents.rpc.digital-energy.io), an x402 pay-per-request Solana RPC endpoint, so a trading agent can pay for its own RPC access inside the same leash.
- Pyth price feeds instead of the admin-set desk price.
- A sell side, an automatic risk check after each trade, owner unfreeze, and multi-stock valuation.

## Repository layout

```
programs/leashvault-desk/src/
  lib.rs              program entry points
  constants.rs        PDA seeds
  state.rs            account structs
  error.rs            DeskError
  instructions/       one file per instruction
programs/leashvault-desk/tests/test_desk.rs   LiteSVM tests
tests/devnet.ts                               devnet tests
```

## Team

- **Frank DePaola**: specification (overview, shared core and trading requirements, red-team revisions); full program implementation, LiteSVM and devnet test suites, devnet deployment.
- **Yatharth Singh**: original AgentVault concept (agent payments to approved recipients) and the pay-side requirements in the team specification. The pay side was not implemented in this build.