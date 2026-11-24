use {
    anchor_lang::{
        prelude::Pubkey, solana_program::instruction::Instruction, AccountDeserialize,
        InstructionData, ToAccountMetas,
    },
    leashvault_desk::{DeskConfig, DeskTicker},
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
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

fn send_initialize_desk(svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::InitializeDesk {}.data(),
        leashvault_desk::accounts::InitializeDesk {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[signer]).unwrap();
    svm.send_transaction(tx).is_ok()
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

fn send_list_stock(svm: &mut LiteSVM, signer: &Keypair, desk_pda: Pubkey, stock_mint: Pubkey) -> bool {
    let ix = Instruction::new_with_bytes(
        leashvault_desk::id(),
        &leashvault_desk::instruction::DeskListStock {
            stock_mint,
            treasury: Pubkey::new_unique(),
            price_decimals: 2,
        }
        .data(),
        leashvault_desk::accounts::DeskListStock {
            desk_admin: signer.pubkey(),
            desk_config: desk_pda,
            desk_ticker: ticker_pda(stock_mint),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
    );
    send_ix(svm, signer, ix)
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
    let stock_mint = Pubkey::new_unique();
    assert!(send_list_stock(&mut svm, &admin, desk_pda, stock_mint));
    (svm, desk_pda, admin, stock_mint)
}

// --- tests ---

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
    let stock_mint = Pubkey::new_unique();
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
    let stock_mint = Pubkey::new_unique();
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