use {
    anchor_lang::{
        prelude::Pubkey, solana_program::instruction::Instruction, AccountDeserialize,
        InstructionData, ToAccountMetas,
    },
    leashvault_desk::DeskConfig,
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
