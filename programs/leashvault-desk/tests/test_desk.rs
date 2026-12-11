use {
    anchor_lang::{
        prelude::Pubkey, solana_program::instruction::Instruction, AccountDeserialize,
        InstructionData, ToAccountMetas,
    },
    leashvault_desk::{DeskConfig, DeskTicker, TradingPolicy, VaultConfig},
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    litesvm_token::{
        get_spl_account,
        spl_token::{self, instruction::AuthorityType, state::Account as TokenAccountState},
        CreateAssociatedTokenAccount, CreateMint, MintTo, SetAuthority,
    },
};

// --- helpers ---

fn setup() -> (LiteSVM, Pubkey) {
    let program_id = leashvault_desk::id();
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!("../../../target/deploy/leashvault_desk.so");
    svm.add_program(program_id, bytes).unwrap();
    let (desk_pda, _) = Pubkey::find_program_address(&[b"desk"], &program_id);
    (svm, desk_pda)
}

fn funded_wallet(svm: &mut LiteSVM) -> Keypair {
    let kp = Keypair::new();
    svm.airdrop(&kp.pubkey(), 1_000_000_000).unwrap();
    kp
}

fn send_initialize_desk_with_mint(
    svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey, usdc_mint: Pubkey,
) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::InitializeDesk {}.data(),
        leashvault_desk::accounts::InitializeDesk {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            usdc_mint,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn send_initialize_desk(svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey) -> bool {
    let usdc_mint = CreateMint::new(svm, signer).decimals(6).send().unwrap();
    send_initialize_desk_with_mint(svm, signer, desk_pda, usdc_mint)
}

fn read_desk(svm: &LiteSVM, desk_pda: Pubkey) -> DeskConfig {
    let account = svm.get_account(&desk_pda).expect("desk account missing");
    DeskConfig::try_deserialize(&mut account.data.as_slice()).unwrap()
}

fn send_ix(svm: &mut LiteSVM, signer: &Keypair, ix: Instruction) -> bool {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[signer]).unwrap();
    svm.send_transaction(tx).is_ok()
}

fn ticker_pda(stock_mint: Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"desk_ticker", stock_mint.as_ref()], &leashvault_desk::id()).0
}

fn create_stock_mint(svm: &mut LiteSVM, admin: &Keypair) -> Pubkey {
    // Whole shares (0 decimals); admin creates it, then hands mint authority to the ticker PDA
    let mint = CreateMint::new(svm, admin).decimals(0).send().unwrap();
    let pda = ticker_pda(mint);
    SetAuthority::new(svm, admin, &mint, AuthorityType::MintTokens)
        .new_authority(&pda)
        .send()
        .unwrap();
    mint
}

fn send_list_stock_with_treasury(
    svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey, stock_mint: Pubkey, treasury: Pubkey,
) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::DeskListStock { price_decimals: 2 }.data(),
        leashvault_desk::accounts::DeskListStock {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            stock_mint,
            treasury,
            desk_ticker: ticker_pda(stock_mint),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn send_list_stock(svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey, stock_mint: Pubkey) -> bool {
    // A valid treasury: the desk's USDC, owned by this stock's ticker PDA
    let usdc = read_desk(svm, desk_pda).usdc_mint;
    let treasury = CreateAssociatedTokenAccount::new(svm, signer, &usdc)
        .owner(&ticker_pda(stock_mint))
        .send()
        .unwrap();
    send_list_stock_with_treasury(svm, signer, desk_pda, stock_mint, treasury)
}

fn read_ticker(svm: &LiteSVM, stock_mint: Pubkey) -> DeskTicker {
    let account = svm.get_account(&ticker_pda(stock_mint)).expect("ticker account missing");
    DeskTicker::try_deserialize(&mut account.data.as_slice()).unwrap()
}

fn send_set_price(
    svm: &mut LiteSVM,
    signer: &Keypair,
    desk_pda: Pubkey,
    stock_mint: Pubkey,
    price: u64,
) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::DeskSetPrice { price }.data(),
        leashvault_desk::accounts::DeskSetPrice {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            desk_ticker: ticker_pda(stock_mint),
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn desk_with_listed_stock() -> (LiteSVM, Pubkey, Keypair, Pubkey) {
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    let stock_mint = create_stock_mint(&mut svm, &admin);
    assert!(send_list_stock(&mut svm, &admin, desk_pda, stock_mint));
    (svm, desk_pda, admin, stock_mint)
}

struct Treasury {
    svm: LiteSVM,
    desk_pda: Pubkey,
    admin: Keypair,
    stock_mint: Pubkey,
    usdc_mint: Pubkey,
    admin_usdc: Pubkey,
    treasury: Pubkey,
}

fn desk_with_treasury() -> Treasury {
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    let usdc_mint = CreateMint::new(&mut svm, &admin).decimals(6).send().unwrap();
    assert!(send_initialize_desk_with_mint(&mut svm, &admin, desk_pda, usdc_mint));

    // Mock USDC with 6 decimals; the admin is the mint authority
    // Admin's USDC account, holding 1,000 USDC
    let admin_usdc = CreateAssociatedTokenAccount::new(&mut svm, &admin, &usdc_mint).send().unwrap();
    MintTo::new(&mut svm, &admin, &usdc_mint, &admin_usdc, 1_000_000_000).send().unwrap();

    // The treasury: a USDC account owned by the ticker's PDA
    let stock_mint = create_stock_mint(&mut svm, &admin);
    let treasury = CreateAssociatedTokenAccount::new(&mut svm, &admin, &usdc_mint)
        .owner(&ticker_pda(stock_mint))
        .send()
        .unwrap();
    assert!(send_list_stock_with_treasury(&mut svm, &admin, desk_pda, stock_mint, treasury));

    Treasury { svm, desk_pda, admin, stock_mint, usdc_mint, admin_usdc, treasury }
}

fn token_balance(svm: &LiteSVM, account: Pubkey) -> u64 {
    get_spl_account::<TokenAccountState>(svm, &account).unwrap().amount
}

fn send_fund(
    svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey, stock_mint: Pubkey,
    usdc_mint: Pubkey, source: Pubkey, treasury: Pubkey, amount: u64,
) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::FundDeskTreasury { amount }.data(),
        leashvault_desk::accounts::FundDeskTreasury {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            desk_ticker: ticker_pda(stock_mint),
            usdc_mint,
            admin_source: source,
            treasury,
            token_program: spl_token::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn send_fund_treasury(t: &mut Treasury, signer: &Keypair, source: Pubkey, amount: u64) -> bool {
    let (desk, stock, usdc, treasury) = (t.desk_pda, t.stock_mint, t.usdc_mint, t.treasury);
    send_fund(&mut t.svm, signer, desk, stock, usdc, source, treasury, amount)
}

// --- tests ---
fn vault_pda(owner: Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"vault", owner.as_ref()], &leashvault_desk::id()).0
}
fn trading_cash_pda(vault: Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"trading_cash", vault.as_ref()], &leashvault_desk::id()).0
}
fn vault_shares_pda(vault: &Pubkey, stock_mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[b"vault_shares", vault.as_ref(), stock_mint.as_ref()],
        &leashvault_desk::ID,
    ).0
}
fn policy_pda(vault: Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"trading_policy", vault.as_ref()], &leashvault_desk::id()).0
}

fn send_initialize_vault(svm: &mut LiteSVM, owner: &Keypair, desk_pda: Pubkey, usdc_mint: Pubkey) -> bool {
    let vault = vault_pda(owner.pubkey());
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::InitializeVault {}.data(),
        leashvault_desk::accounts::InitializeVault {
            owner: owner.pubkey(),
            vault_config: vault,
            desk_config: desk_pda,
            usdc_mint,
            trading_cash: trading_cash_pda(vault),
            token_program: spl_token::ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, owner, ix)
}

fn send_set_trading_agent(svm: &mut LiteSVM, signer: &Keypair, vault_owner: Pubkey, agent: Pubkey) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::SetTradingAgent { agent }.data(),
        leashvault_desk::accounts::SetTradingAgent {
            owner: signer.pubkey(),
            vault_config: vault_pda(vault_owner),
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn send_configure_policy(
    svm: &mut LiteSVM, signer: &Keypair, vault_owner: Pubkey, desk_pda: Pubkey,
    tickers: &[Pubkey], per_trade_cap: u64, daily_trade_cap: u64, minimum_trade_size: u64, drawdown_bps: u16,
) -> bool {
    let vault = vault_pda(vault_owner);
    let t = |i: usize| tickers.get(i).map(|m| ticker_pda(*m));
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::ConfigureTradingPolicy {
            per_trade_cap, daily_trade_cap, minimum_trade_size, drawdown_bps,
        }
        .data(),
        leashvault_desk::accounts::ConfigureTradingPolicy {
            owner: signer.pubkey(),
            vault_config: vault,
            desk_config: desk_pda,
            trading_policy: policy_pda(vault),
            ticker_1: t(0),
            ticker_2: t(1),
            ticker_3: t(2),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}

fn read_vault(svm: &LiteSVM, owner: Pubkey) -> VaultConfig {
    let a = svm.get_account(&vault_pda(owner)).expect("vault missing");
    VaultConfig::try_deserialize(&mut a.data.as_slice()).unwrap()
}
fn read_policy(svm: &LiteSVM, owner: Pubkey) -> TradingPolicy {
    let a = svm.get_account(&policy_pda(vault_pda(owner))).expect("policy missing");
    TradingPolicy::try_deserialize(&mut a.data.as_slice()).unwrap()
}

struct VaultSetup {
    svm: LiteSVM,
    desk_pda: Pubkey,
    owner: Keypair,
    usdc_mint: Pubkey,
    stock_mint: Pubkey,
    admin: Keypair,
}

fn vault_setup() -> VaultSetup {
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    let usdc_mint = CreateMint::new(&mut svm, &admin).decimals(6).send().unwrap();
    assert!(send_initialize_desk_with_mint(&mut svm, &admin, desk_pda, usdc_mint));
    let stock_mint = create_stock_mint(&mut svm, &admin);
    assert!(send_list_stock(&mut svm, &admin, desk_pda, stock_mint));
    assert!(send_set_price(&mut svm, &admin, desk_pda, stock_mint, 25_000));
    let owner = funded_wallet(&mut svm);
    assert!(send_initialize_vault(&mut svm, &owner, desk_pda, usdc_mint));
    VaultSetup { svm, desk_pda, admin, owner, usdc_mint, stock_mint }
}
fn owner_usdc_with(s: &mut VaultSetup, amount: u64) -> Pubkey {
    let owner_usdc = CreateAssociatedTokenAccount::new(&mut s.svm, &s.owner, &s.usdc_mint).send().unwrap();
    MintTo::new(&mut s.svm, &s.admin, &s.usdc_mint, &owner_usdc, amount).send().unwrap();
    owner_usdc
}

fn set_default_policy(s: &mut VaultSetup) {
    // 500 USDC per trade, 2,000 per day, 1 minimum, 20% drawdown
    let owner_pk = s.owner.pubkey();
    let (desk, stock) = (s.desk_pda, s.stock_mint);
    assert!(send_configure_policy(&mut s.svm, &s.owner, owner_pk, desk, &[stock], 500_000_000, 2_000_000_000, 1_000_000, 2_000));
}

fn send_deposit(
    svm: &mut LiteSVM, signer: &Keypair, vault_owner: Pubkey, usdc_mint: Pubkey, source: Pubkey, amount: u64,
) -> bool {
    let vault = vault_pda(vault_owner);
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::DepositTrading { amount }.data(),
        leashvault_desk::accounts::DepositTrading {
            owner: signer.pubkey(),
            vault_config: vault,
            trading_policy: policy_pda(vault),
            usdc_mint,
            owner_usdc: source,
            trading_cash: trading_cash_pda(vault),
            token_program: spl_token::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}
fn send_withdraw(
    svm: &mut LiteSVM, signer: &Keypair, vault_owner: Pubkey, usdc_mint: Pubkey, dest: Pubkey, amount: u64,
) -> bool {
    let vault = vault_pda(vault_owner);
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::WithdrawTrading { amount }.data(),
        leashvault_desk::accounts::WithdrawTrading {
            owner: signer.pubkey(),
            vault_config: vault,
            trading_policy: policy_pda(vault),
            usdc_mint,
            owner_usdc: dest,
            trading_cash: trading_cash_pda(vault),
            token_program: spl_token::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
}
fn send_buy(
    svm: &mut LiteSVM, agent: &Keypair, owner: Pubkey,
    stock_mint: Pubkey, usdc_mint: Pubkey, shares: u64, version: u64,
) -> bool {
    let vault = vault_pda(owner);
    let treasury = read_ticker(svm, stock_mint).treasury;
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::ExecuteBuy { shares, expected_policy_version: version }.data(),
        leashvault_desk::accounts::ExecuteBuy {
            trading_agent: agent.pubkey(),
            vault_config: vault,
            trading_policy: policy_pda(vault),
            desk_ticker: ticker_pda(stock_mint),
            stock_mint,
            usdc_mint,
            trading_cash: trading_cash_pda(vault),
            treasury,
            vault_shares: vault_shares_pda(&vault, &stock_mint),
            token_program: spl_token::ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, agent, ix)
}
fn buy_setup() -> (VaultSetup, Keypair) {
    // Vault with the default policy (500/trade, 2,000/day, 1 min)
    let mut s = vault_setup();
    set_default_policy(&mut s);
    // Owner deposits 3,000 USDC
    let source = owner_usdc_with(&mut s, 3_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 3_000_000_000));
    // Owner appoints a funded agent
    let agent = funded_wallet(&mut s.svm);
    assert!(send_set_trading_agent(&mut s.svm, &s.owner, owner_pk, agent.pubkey()));
    (s, agent)
}
fn send_check_risk(svm: &mut LiteSVM, caller: &Keypair, owner: Pubkey, stock_mint: Pubkey, usdc_mint: Pubkey) -> bool {
    let vault = vault_pda(owner);
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::CheckRisk {}.data(),
        leashvault_desk::accounts::CheckRisk {
            caller: caller.pubkey(),
            vault_config: vault,
            trading_policy: policy_pda(vault),
            desk_ticker: ticker_pda(stock_mint),
            stock_mint,
            usdc_mint,
            trading_cash: trading_cash_pda(vault),
            vault_shares: vault_shares_pda(&vault, &stock_mint),
        }
        .to_account_metas(None),
    );
    send_ix(svm, caller, ix)
}

fn risk_setup() -> (VaultSetup, Keypair) {
    // Owner deposits 1,000 USDC -> peak 1,000
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let source = owner_usdc_with(&mut s, 1_000_000_000);
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 1_000_000_000));
    // Agent appointed and buys 2 shares at $250 -> 500 cash + 2 shares
    let agent = funded_wallet(&mut s.svm);
    assert!(send_set_trading_agent(&mut s.svm, &s.owner, owner_pk, agent.pubkey()));
    assert!(send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1));
    s.svm.expire_blockhash();
    (s, agent)
}
fn usd(units: u64) -> String {
    format!("${:.2}", units as f64 / 1_000_000.0)
}
#[test]
fn req59_initialize_desk_records_admin() {
    // Given a fresh chain and a funded admin
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    // When the admin initializes the desk
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    // Then the admin is recorded
    assert_eq!(read_desk(&svm, desk_pda).desk_admin, admin.pubkey());
}

#[test]
fn req59_second_initialize_is_rejected() {
    // Given a desk already set up by the admin
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    // When another wallet tries to initialize it again
    let attacker = funded_wallet(&mut svm);
    let ok = send_initialize_desk(&mut svm, &attacker, desk_pda);
    // Then it is rejected and the admin is unchanged
    assert!(!ok, "second initialize should fail");
    assert_eq!(read_desk(&svm, desk_pda).desk_admin, admin.pubkey());
}

#[test]
fn req30_admin_can_list_stock() {
    // Given an initialized desk
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    // When the admin lists a stock
    let stock_mint = create_stock_mint(&mut svm, &admin);
    assert!(send_list_stock(&mut svm, &admin, desk_pda, stock_mint));
    // Then it is recorded as desk-listed, with no price yet
    let ticker = read_ticker(&svm, stock_mint);
    assert!(ticker.listed);
    assert_eq!(ticker.stock_mint, stock_mint);
    assert_eq!(ticker.desk_price, 0);
}

#[test]
fn req60_non_admin_cannot_list_stock() {
    // Given a desk owned by the admin
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    // When a different wallet tries to list a stock
    let attacker = funded_wallet(&mut svm);
    let stock_mint = create_stock_mint(&mut svm, &admin);
    let ok = send_list_stock(&mut svm, &attacker, desk_pda, stock_mint);
    // Then it is rejected and no ticker account exists
    assert!(!ok, "non-admin listing should fail");
    assert!(svm.get_account(&ticker_pda(stock_mint)).is_none());
}

#[test]
fn req31_admin_sets_price() {
    // Given a listed stock
    let (mut svm, desk_pda, admin, stock_mint) = desk_with_listed_stock();
    // When the admin sets a price of $250.00 (25000 with 2 decimals)
    assert!(send_set_price(&mut svm, &admin, desk_pda, stock_mint, 25_000));
    // Then the stored price is updated
    assert_eq!(read_ticker(&svm, stock_mint).desk_price, 25_000);
}

#[test]
fn req61_zero_price_rejected() {
    // Given a listed stock with a price
    let (mut svm, desk_pda, admin, stock_mint) = desk_with_listed_stock();
    assert!(send_set_price(&mut svm, &admin, desk_pda, stock_mint, 25_000));
    // When the admin sets the price to zero
    let ok = send_set_price(&mut svm, &admin, desk_pda, stock_mint, 0);
    // Then it is rejected and the old price stays
    assert!(!ok, "zero price should fail");
    assert_eq!(read_ticker(&svm, stock_mint).desk_price, 25_000);
}

#[test]
fn req60_non_admin_cannot_set_price() {
    // Given a listed stock with a price
    let (mut svm, desk_pda, admin, stock_mint) = desk_with_listed_stock();
    assert!(send_set_price(&mut svm, &admin, desk_pda, stock_mint, 25_000));
    // When another wallet tries to change the price
    let attacker = funded_wallet(&mut svm);
    let ok = send_set_price(&mut svm, &attacker, desk_pda, stock_mint, 1);
    // Then it is rejected and the price is unchanged
    assert!(!ok, "non-admin price change should fail");
    assert_eq!(read_ticker(&svm, stock_mint).desk_price, 25_000);
}

#[test]
fn req32_admin_funds_treasury() {
    // Given a listed stock with an empty treasury and an admin holding 1,000 USDC
    let mut t = desk_with_treasury();
    let admin = t.admin.insecure_clone();
    // When the admin funds the treasury with 100 USDC
    let source = t.admin_usdc;
    assert!(send_fund_treasury(&mut t, &admin, source, 100_000_000));
    // Then the treasury holds 100 and the admin has 900
    assert_eq!(token_balance(&t.svm, t.treasury), 100_000_000);
    assert_eq!(token_balance(&t.svm, t.admin_usdc), 900_000_000);
}

#[test]
fn req60_non_admin_cannot_fund_treasury() {
    // Given an attacker holding their own USDC
    let mut t = desk_with_treasury();
    let attacker = funded_wallet(&mut t.svm);
    let attacker_usdc = CreateAssociatedTokenAccount::new(&mut t.svm, &attacker, &t.usdc_mint).send().unwrap();
    MintTo::new(&mut t.svm, &t.admin, &t.usdc_mint, &attacker_usdc, 50_000_000).send().unwrap();
    // When the attacker tries to fund the treasury
    let ok = send_fund_treasury(&mut t, &attacker, attacker_usdc, 50_000_000);
    // Then it is rejected and the treasury stays empty
    assert!(!ok, "non-admin funding should fail");
    assert_eq!(token_balance(&t.svm, t.treasury), 0);
}

#[test]
fn zero_amount_funding_rejected() {
    let mut t = desk_with_treasury();
    let admin = t.admin.insecure_clone();
    let source = t.admin_usdc;
    let ok = send_fund_treasury(&mut t, &admin, source, 0);
    assert!(!ok, "zero funding should fail");
    assert_eq!(token_balance(&t.svm, t.treasury), 0);
}

#[test]
fn listing_rejects_treasury_with_wrong_mint() {
    // Given a desk and a treasury holding a fake token
    let mut t = desk_with_treasury();
    let admin = t.admin.insecure_clone();
    let fake_mint = CreateMint::new(&mut t.svm, &admin).decimals(6).send().unwrap();
    let stock2 = create_stock_mint(&mut t.svm, &admin);
    let fake_treasury = CreateAssociatedTokenAccount::new(&mut t.svm, &admin, &fake_mint)
        .owner(&ticker_pda(stock2))
        .send()
        .unwrap();
    // When the admin lists a stock with that treasury
    let desk = t.desk_pda;
    let ok = send_list_stock_with_treasury(&mut t.svm, &admin, desk, stock2, fake_treasury);
    // Then the listing is rejected
    assert!(!ok, "treasury with a non-desk mint should be rejected");
    assert!(t.svm.get_account(&ticker_pda(stock2)).is_none());
}

#[test]
fn listing_rejects_mint_not_controlled_by_desk() {
    // Given a stock mint the admin still controls (authority not handed to the ticker PDA)
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    let stock_mint = CreateMint::new(&mut svm, &admin).decimals(0).send().unwrap();
    // When the admin lists it
    let ok = send_list_stock(&mut svm, &admin, desk_pda, stock_mint);
    // Then it is rejected
    assert!(!ok, "mint not controlled by the desk should be rejected");
}

#[test]
fn listing_rejects_treasury_not_owned_by_ticker() {
    // Given a USDC account owned by the admin instead of the ticker PDA
    let (mut svm, desk_pda) = setup();
    let admin = funded_wallet(&mut svm);
    assert!(send_initialize_desk(&mut svm, &admin, desk_pda));
    let usdc = read_desk(&svm, desk_pda).usdc_mint;
    let stock_mint = create_stock_mint(&mut svm, &admin);
    let wrong_treasury = CreateAssociatedTokenAccount::new(&mut svm, &admin, &usdc).send().unwrap();
    // When the admin lists with it
    let ok = send_list_stock_with_treasury(&mut svm, &admin, desk_pda, stock_mint, wrong_treasury);
    // Then it is rejected
    assert!(!ok, "treasury not owned by the ticker should be rejected");
}
#[test]
fn req01_initialize_vault_records_owner() {
    let s = vault_setup();
    let vault = read_vault(&s.svm, s.owner.pubkey());
    assert_eq!(vault.owner, s.owner.pubkey());
    assert!(!vault.is_frozen);
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(s.owner.pubkey()))), 0);
}

#[test]
fn req02_second_vault_for_same_owner_rejected() {
    let mut s = vault_setup();
    s.svm.expire_blockhash(); // make the retry a genuinely new transaction
    let ok = send_initialize_vault(&mut s.svm, &s.owner, s.desk_pda, s.usdc_mint);
    assert!(!ok, "second vault should fail");
}

#[test]
fn req03_owner_sets_trading_agent() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let agent = Keypair::new().pubkey();
    assert!(send_set_trading_agent(&mut s.svm, &s.owner, owner_pk, agent));
    assert_eq!(read_vault(&s.svm, owner_pk).trading_agent, agent);
}

#[test]
fn req03_non_owner_cannot_set_agent() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let attacker = funded_wallet(&mut s.svm);
    let ok = send_set_trading_agent(&mut s.svm, &attacker, owner_pk, attacker.pubkey());
    assert!(!ok, "non-owner should fail");
    assert_eq!(read_vault(&s.svm, owner_pk).trading_agent, Pubkey::default());
}

#[test]
fn req34_owner_configures_policy_and_version_bumps() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let stock = s.stock_mint;
    // 500 USDC per trade, 2,000 per day, 1 minimum, 20% drawdown
    assert!(send_configure_policy(&mut s.svm, &s.owner, owner_pk, s.desk_pda, &[stock], 500_000_000, 2_000_000_000, 1_000_000, 2_000));
    let p = read_policy(&s.svm, owner_pk);
    assert_eq!(p.approved_count, 1);
    assert_eq!(p.approved_tickers[0], stock);
    assert_eq!(p.cash_mint, s.usdc_mint);
    assert_eq!(p.version, 1);
    // Update: version goes to 2, mirrored in the vault
    s.svm.expire_blockhash();
    assert!(send_configure_policy(&mut s.svm, &s.owner, owner_pk, s.desk_pda, &[stock], 500_000_000, 2_000_000_000, 1_000_000, 2_000));
    assert_eq!(read_policy(&s.svm, owner_pk).version, 2);
    assert_eq!(read_vault(&s.svm, owner_pk).trading_policy_version, 2);
}

#[test]
fn req52_invalid_limits_rejected() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let stock = s.stock_mint;
    // minimum (600) above per-trade cap (500)
    let ok = send_configure_policy(&mut s.svm, &s.owner, owner_pk, s.desk_pda, &[stock], 500_000_000, 2_000_000_000, 600_000_000, 2_000);
    assert!(!ok, "invalid limits should fail");
}

#[test]
fn req33_unlisted_ticker_rejected() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let admin = funded_wallet(&mut s.svm);
    let unlisted = create_stock_mint(&mut s.svm, &admin); // never listed on the desk
    let ok = send_configure_policy(&mut s.svm, &s.owner, owner_pk, s.desk_pda, &[unlisted], 500_000_000, 2_000_000_000, 1_000_000, 2_000);
    assert!(!ok, "unlisted ticker should fail");
}

#[test]
fn duplicate_ticker_rejected() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let stock = s.stock_mint;
    let ok = send_configure_policy(&mut s.svm, &s.owner, owner_pk, s.desk_pda, &[stock, stock], 500_000_000, 2_000_000_000, 1_000_000, 2_000);
    assert!(!ok, "duplicate ticker should fail");
}

#[test]
fn non_owner_cannot_configure_policy() {
    let mut s = vault_setup();
    let owner_pk = s.owner.pubkey();
    let stock = s.stock_mint;
    let attacker = funded_wallet(&mut s.svm);
    let ok = send_configure_policy(&mut s.svm, &attacker, owner_pk, s.desk_pda, &[stock], 500_000_000, 2_000_000_000, 1_000_000, 2_000);
    assert!(!ok, "non-owner should fail");
}
#[test]
fn req46_first_deposit_sets_peak() {
    // Given a vault with a policy and an owner holding 2,000 USDC
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let source = owner_usdc_with(&mut s, 2_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    // When the owner deposits 1,000 USDC
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 1_000_000_000));
    // Then trading cash holds 1,000 and the peak is 1,000
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 1_000_000_000);
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 1_000_000_000);
}

#[test]
fn req47_later_deposit_raises_peak() {
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let source = owner_usdc_with(&mut s, 2_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 1_000_000_000));
    // When the owner deposits another 500
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 500_000_000));
    // Then the peak rises by 500
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 1_500_000_000);
}

#[test]
fn non_owner_cannot_deposit_into_vault() {
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    let attacker = funded_wallet(&mut s.svm);
    let attacker_usdc = CreateAssociatedTokenAccount::new(&mut s.svm, &attacker, &usdc).send().unwrap();
    MintTo::new(&mut s.svm, &s.admin, &usdc, &attacker_usdc, 100_000_000).send().unwrap();
    let ok = send_deposit(&mut s.svm, &attacker, owner_pk, usdc, attacker_usdc, 100_000_000);
    assert!(!ok, "non-owner deposit should fail");
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 0);
}

#[test]
fn zero_deposit_rejected() {
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let source = owner_usdc_with(&mut s, 2_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    let ok = send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, source, 0);
    assert!(!ok, "zero deposit should fail");
}
#[test]
fn req42_agent_buys_shares() {
    // Given a funded vault with an agent
    let (mut s, agent) = buy_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    let vault = vault_pda(owner_pk);
    let treasury = read_ticker(&s.svm, stock).treasury;
    let treasury_before = token_balance(&s.svm, treasury);
    // When the agent buys 2 shares at $250 (version 1 = current policy)
    assert!(send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1));
    // Then 500 USDC moved to the treasury and the vault holds 2 shares
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault)), 2_500_000_000);
    assert_eq!(token_balance(&s.svm, treasury), treasury_before + 500_000_000);
    assert_eq!(token_balance(&s.svm, vault_shares_pda(&vault, &stock)), 2);
    assert_eq!(read_policy(&s.svm, owner_pk).daily_traded, 500_000_000);
}
#[test]
fn wrong_agent_cannot_buy() {
    let (mut s, _agent) = buy_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the OWNER (not the agent) tries to buy
    let ok = send_buy(&mut s.svm, &s.owner, owner_pk, stock, usdc, 1, 1);
    // Then it fails and cash is untouched
    assert!(!ok, "only the trading agent may buy");
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 3_000_000_000);
}

#[test]
fn req37_stale_policy_version_rejected() {
    let (mut s, agent) = buy_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the agent claims version 0 (current is 1)
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 1, 0);
    assert!(!ok, "stale version must be refused");
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 3_000_000_000);
}

#[test]
fn req40_trade_over_per_trade_cap_rejected() {
    let (mut s, agent) = buy_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the agent buys 3 shares = $750, over the $500 cap
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 3, 1);
    assert!(!ok, "over per-trade cap must be refused");
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 3_000_000_000);
}

#[test]
fn req41_daily_cap_enforced() {
    let (mut s, agent) = buy_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // Given four $500 buys = exactly the $2,000 daily cap
    for _ in 0..4 {
        assert!(send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1));
        s.svm.expire_blockhash();
    }
    // When the agent tries a fifth
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1);
    // Then it fails and the day's total stays at the cap
    assert!(!ok, "fifth buy must exceed the daily cap");
    assert_eq!(read_policy(&s.svm, owner_pk).daily_traded, 2_000_000_000);
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 1_000_000_000);
}
#[test]
fn risk_price_rise_raises_peak() {
    let (mut s, _agent) = risk_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the price rises to $300 and anyone checks risk
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 30_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    // Then the peak follows the value up, and the vault stays open
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 1_100_000_000);
    assert!(!read_vault(&s.svm, owner_pk).is_frozen);
}

#[test]
fn risk_dip_to_floor_does_not_freeze() {
    let (mut s, _agent) = risk_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the price drops to $150 -> value exactly $800 (the floor)
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 15_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    // Then not frozen, and the peak is unchanged
    assert!(!read_vault(&s.svm, owner_pk).is_frozen);
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 1_000_000_000);
}

#[test]
fn risk_drawdown_breach_freezes_vault() {
    let (mut s, _agent) = risk_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // When the price drops to $100 -> value $700, below the $800 floor
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 10_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    // Then the vault is frozen
    assert!(read_vault(&s.svm, owner_pk).is_frozen);
}

#[test]
fn frozen_vault_refuses_agent_buy() {
    let (mut s, agent) = risk_setup();
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    // Given a vault frozen by a drawdown
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 10_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    // When the agent tries to buy 1 share ($100, well inside every cap)
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 1, 1);
    // Then it is refused and cash is untouched
    assert!(!ok, "frozen vault must refuse trades");
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 500_000_000);
}
#[test]
fn owner_withdraws_cash_and_peak_drops() {
    // Given 1,000 deposited (owner's own account now holds 0)
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let wallet = owner_usdc_with(&mut s, 1_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 1_000_000_000));
    // When the owner withdraws 400
    assert!(send_withdraw(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 400_000_000));
    // Then cash moved back and the peak dropped by the same amount
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 600_000_000);
    assert_eq!(token_balance(&s.svm, wallet), 400_000_000);
    assert_eq!(read_policy(&s.svm, owner_pk).peak_value, 600_000_000);
}

#[test]
fn non_owner_cannot_withdraw() {
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let wallet = owner_usdc_with(&mut s, 1_000_000_000);
    let (owner_pk, usdc) = (s.owner.pubkey(), s.usdc_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 1_000_000_000));
    // When an attacker tries to withdraw
    let attacker = funded_wallet(&mut s.svm);
    let ok = send_withdraw(&mut s.svm, &attacker, owner_pk, usdc, wallet, 400_000_000);
    // Then it fails and the vault keeps everything
    assert!(!ok, "only the owner may withdraw");
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 1_000_000_000);
}

#[test]
fn owner_can_withdraw_from_frozen_vault() {
    // Given a vault frozen by a drawdown (same story as risk_setup)
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let wallet = owner_usdc_with(&mut s, 1_000_000_000);
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 1_000_000_000));
    let agent = funded_wallet(&mut s.svm);
    assert!(send_set_trading_agent(&mut s.svm, &s.owner, owner_pk, agent.pubkey()));
    assert!(send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1));
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 10_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    assert!(read_vault(&s.svm, owner_pk).is_frozen);
    // When the owner pulls out all remaining cash
    assert!(send_withdraw(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 500_000_000));
    // Then the owner has it, and the vault stays frozen for the agent
    assert_eq!(token_balance(&s.svm, wallet), 500_000_000);
    assert_eq!(token_balance(&s.svm, trading_cash_pda(vault_pda(owner_pk))), 0);
    assert!(read_vault(&s.svm, owner_pk).is_frozen);
}
#[test]
fn demo_story() {
    println!("\n=== LeashVault: an AI trading agent on an on-chain leash ===\n");

    // 1. Desk lists a mock stock at $250; owner opens a vault with a policy
    let mut s = vault_setup();
    set_default_policy(&mut s);
    let wallet = owner_usdc_with(&mut s, 1_000_000_000);
    let (owner_pk, usdc, stock) = (s.owner.pubkey(), s.usdc_mint, s.stock_mint);
    let vault = vault_pda(owner_pk);
    println!("1. Desk lists stock at $250.00. Owner sets the leash:");
    println!("   max $500/trade, $2,000/day, freeze at 20% drawdown");

    // 2. Owner funds the vault
    assert!(send_deposit(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 1_000_000_000));
    println!("2. Owner deposits {}. Peak = {}",
        usd(1_000_000_000), usd(read_policy(&s.svm, owner_pk).peak_value));

    // 3. Owner appoints the agent
    let agent = funded_wallet(&mut s.svm);
    assert!(send_set_trading_agent(&mut s.svm, &s.owner, owner_pk, agent.pubkey()));
    println!("3. Owner appoints the trading agent");

    // 4. Agent buys inside the leash
    assert!(send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 2, 1));
    s.svm.expire_blockhash();
    println!("4. Agent buys 2 shares ($500): OK. Cash {}, shares {}",
        usd(token_balance(&s.svm, trading_cash_pda(vault))),
        token_balance(&s.svm, vault_shares_pda(&vault, &stock)));

    // 5. Agent tries to break the leash
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 3, 1);
    assert!(!ok);
    s.svm.expire_blockhash();
    println!("5. Agent tries 3 shares ($750, over the $500 cap): REFUSED");

    // 6. Price rises -> peak follows
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 30_000));
    let keeper = funded_wallet(&mut s.svm);
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    s.svm.expire_blockhash();
    println!("6. Price rises to $300. Risk check: peak raised to {}",
        usd(read_policy(&s.svm, owner_pk).peak_value));

    // 7. Price crashes -> vault freezes
    assert!(send_set_price(&mut s.svm, &s.admin, s.desk_pda, stock, 10_000));
    assert!(send_check_risk(&mut s.svm, &keeper, owner_pk, stock, usdc));
    s.svm.expire_blockhash();
    assert!(read_vault(&s.svm, owner_pk).is_frozen);
    println!("7. Price crashes to $100. Value $700 < floor $880: VAULT FROZEN");

    // 8. Agent is stopped
    let ok = send_buy(&mut s.svm, &agent, owner_pk, stock, usdc, 1, 1);
    assert!(!ok);
    s.svm.expire_blockhash();
    println!("8. Agent tries to buy 1 share: REFUSED (frozen)");

    // 9. Owner still has full access
    assert!(send_withdraw(&mut s.svm, &s.owner, owner_pk, usdc, wallet, 500_000_000));
    println!("9. Owner withdraws {} from the frozen vault: OK",
        usd(token_balance(&s.svm, wallet)));

    println!("\n=== The agent trades only inside the leash. The owner never loses control. ===\n");
}