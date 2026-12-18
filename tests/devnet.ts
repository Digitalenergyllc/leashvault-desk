import * as anchor from "@anchor-lang/core";
import {
  TOKEN_2022_PROGRAM_ID, AuthorityType, createMint, setAuthority,
  getOrCreateAssociatedTokenAccount, mintTo, getAccount,
} from "@solana/spl-token";
import { assert } from "chai";
import { readFileSync } from "fs";
const idl = JSON.parse(readFileSync("target/idl/leashvault_desk.json", "utf8"));

const { Keypair, PublicKey, SystemProgram, Transaction, LAMPORTS_PER_SOL } = anchor.web3;
const BN = (anchor as any).default.BN; // ESM: BN lives on the default export

describe("LeashVault on devnet", () => {
    // Wait for "confirmed" (cluster-voted) state, so a load-balanced RPC
  // never simulates against a server that hasn't seen our last tx yet
  const env = anchor.AnchorProvider.env();
  const provider = new anchor.AnchorProvider(
    new anchor.web3.Connection(env.connection.rpcEndpoint, "confirmed"),
    env.wallet,
    { commitment: "confirmed", preflightCommitment: "confirmed" },
  );
  anchor.setProvider(provider);
  const program = new anchor.Program(idl, provider) as any;
  const conn = provider.connection;
  const payer = (provider.wallet as any).payer; // deploy wallet = desk admin + mock USDC authority
  const T22 = TOKEN_2022_PROGRAM_ID;

  // Helpers
  const pda = (...seeds: Buffer[]) => PublicKey.findProgramAddressSync(seeds, program.programId)[0];
  const link = (sig: string) => console.log(`      https://explorer.solana.com/tx/${sig}?cluster=devnet`);

  // Fresh actors every run
  const owner = Keypair.generate();
  const agent = Keypair.generate();

  // Addresses
  const deskConfig = pda(Buffer.from("desk"));
  const vaultConfig = pda(Buffer.from("vault"), owner.publicKey.toBuffer());
  const tradingPolicy = pda(Buffer.from("trading_policy"), vaultConfig.toBuffer());
  const tradingCash = pda(Buffer.from("trading_cash"), vaultConfig.toBuffer());
  let usdcMint: any, stockMint: any, deskTicker: any, treasury: any, vaultShares: any, ownerUsdc: any;

  const cashBalance = async () => Number((await getAccount(conn, tradingCash, undefined, T22)).amount);
  const policy = () => program.account.tradingPolicy.fetch(tradingPolicy);
  const vault = () => program.account.vaultConfig.fetch(vaultConfig);
  const setPrice = (p: number) => program.methods.deskSetPrice(new BN(p))
    .accountsPartial({ deskAdmin: payer.publicKey, deskConfig, deskTicker }).rpc();
  const checkRisk = () => program.methods.checkRisk()
    .accountsPartial({ caller: payer.publicKey, vaultConfig, tradingPolicy, deskTicker, stockMint, usdcMint, tradingCash, vaultShares }).rpc();
  const buy = (shares: number) => program.methods.executeBuy(new BN(shares), new BN(1))
    .accountsPartial({ tradingAgent: agent.publicKey, vaultConfig, tradingPolicy, deskTicker, stockMint, usdcMint, tradingCash, treasury, vaultShares, tokenProgram: T22 })
    .signers([agent]).rpc();

  // A refusal must fail, and fail for the right reason
  async function expectError(p: Promise<any>, code: string) {
    let failed = false;
    try { await p; } catch (e: any) {
      failed = true;
      assert.include(String(e) + JSON.stringify(e?.logs ?? []), code);
    }
    assert.isTrue(failed, `expected ${code}`);
  }

  before(async () => {
    // Fund the fresh owner and agent from the deploy wallet (no faucet needed)
    await provider.sendAndConfirm(new Transaction().add(
      SystemProgram.transfer({ fromPubkey: payer.publicKey, toPubkey: owner.publicKey, lamports: 0.05 * LAMPORTS_PER_SOL }),
      SystemProgram.transfer({ fromPubkey: payer.publicKey, toPubkey: agent.publicKey, lamports: 0.05 * LAMPORTS_PER_SOL }),
    ));
  });

  it("1. Desk is ready (created on first run, reused after)", async () => {
    if (await conn.getAccountInfo(deskConfig)) {
      usdcMint = (await program.account.deskConfig.fetch(deskConfig)).usdcMint;
      console.log("      desk exists, reusing mock USDC", usdcMint.toBase58());
    } else {
      usdcMint = await createMint(conn, payer, payer.publicKey, null, 6, Keypair.generate(), undefined, T22);
      link(await program.methods.initializeDesk()
        .accountsPartial({ deskAdmin: payer.publicKey, deskConfig, usdcMint }).rpc());
    }
  });

  it("2. Desk lists a stock at $250.00", async () => {
    stockMint = await createMint(conn, payer, payer.publicKey, null, 0, Keypair.generate(), undefined, T22);
    deskTicker = pda(Buffer.from("desk_ticker"), stockMint.toBuffer());
    vaultShares = pda(Buffer.from("vault_shares"), vaultConfig.toBuffer(), stockMint.toBuffer());
    // Only the ticker PDA may mint shares; its treasury collects USDC
    await setAuthority(conn, payer, stockMint, payer, AuthorityType.MintTokens, deskTicker, [], undefined, T22);
    treasury = (await getOrCreateAssociatedTokenAccount(conn, payer, usdcMint, deskTicker, true, undefined, undefined, T22)).address;
    link(await program.methods.deskListStock(2)
      .accountsPartial({ deskAdmin: payer.publicKey, deskConfig, stockMint, treasury, deskTicker }).rpc());
    link(await setPrice(25_000));
  });

  it("3. Owner opens a vault and sets the leash ($500/trade, $2,000/day, 20% drawdown)", async () => {
    link(await program.methods.initializeVault()
      .accountsPartial({ owner: owner.publicKey, vaultConfig, deskConfig, usdcMint, tradingCash, tokenProgram: T22 })
      .signers([owner]).rpc());
    link(await program.methods.configureTradingPolicy(new BN(500e6), new BN(2000e6), new BN(1e6), 2000)
      .accountsPartial({ owner: owner.publicKey, vaultConfig, deskConfig, tradingPolicy, ticker1: deskTicker, ticker2: null, ticker3: null })
      .signers([owner]).rpc());
  });

  it("4. Owner deposits $1,000.00 (peak = $1,000.00)", async () => {
    ownerUsdc = (await getOrCreateAssociatedTokenAccount(conn, payer, usdcMint, owner.publicKey, false, undefined, undefined, T22)).address;
    await mintTo(conn, payer, usdcMint, ownerUsdc, payer, 1000e6, [], undefined, T22);
    link(await program.methods.depositTrading(new BN(1000e6))
      .accountsPartial({ owner: owner.publicKey, vaultConfig, tradingPolicy, usdcMint, ownerUsdc, tradingCash, tokenProgram: T22 })
      .signers([owner]).rpc());
    assert.equal(await cashBalance(), 1000e6);
    assert.equal((await policy()).peakValue.toNumber(), 1000e6);
  });

  it("5. Owner appoints the trading agent", async () => {
    link(await program.methods.setTradingAgent(agent.publicKey)
      .accountsPartial({ owner: owner.publicKey, vaultConfig }).signers([owner]).rpc());
  });

  it("6. Agent buys 2 shares ($500) inside the leash", async () => {
    link(await buy(2));
    assert.equal(await cashBalance(), 500e6);
    assert.equal(Number((await getAccount(conn, vaultShares, undefined, T22)).amount), 2);
  });

  it("7. Agent tries 3 shares ($750, over the cap): REFUSED", async () => {
    await new Promise(r => setTimeout(r, 1500)); // let the RPC catch up with step 6
    await expectError(buy(3), "TradeExceedsCap");
    assert.equal(await cashBalance(), 500e6);
  });

  it("8. Price rises to $300: risk check raises peak to $1,100.00", async () => {
    await setPrice(30_000);
    link(await checkRisk());
    assert.equal((await policy()).peakValue.toNumber(), 1100e6);
  });

  it("9. Price crashes to $100: value $700 < floor $880, VAULT FROZEN", async () => {
    await setPrice(10_000);
        // Different signer than step 8, so this tx can never be a duplicate of step 8's check
    link(await program.methods.checkRisk()
      .accountsPartial({ caller: owner.publicKey, vaultConfig, tradingPolicy, deskTicker, stockMint, usdcMint, tradingCash, vaultShares })
      .signers([owner]).rpc());
    assert.isTrue((await vault()).isFrozen);
  });

  it("10. Frozen: agent buy of 1 share is REFUSED", async () => {
    await new Promise(r => setTimeout(r, 1500)); // let the RPC catch up with the freeze
    await expectError(buy(1), "VaultFrozen");
  });

  it("11. Owner withdraws $500.00 from the frozen vault", async () => {
    link(await program.methods.withdrawTrading(new BN(500e6))
      .accountsPartial({ owner: owner.publicKey, vaultConfig, tradingPolicy, usdcMint, ownerUsdc, tradingCash, tokenProgram: T22 })
      .signers([owner]).rpc());
    assert.equal(Number((await getAccount(conn, ownerUsdc, undefined, T22)).amount), 500e6);
    assert.isTrue((await vault()).isFrozen);
  });
});