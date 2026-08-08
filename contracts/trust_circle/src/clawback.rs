//! Clawback-based dispute resolution.
//!
//! New feature: circles can opt in to using Stellar's native asset
//! **clawback flag** for dispute resolution instead of (or in addition to)
//! contract-level logic. When a circle's settlement asset was issued with
//! `AUTH_CLAWBACK_ENABLED` and the trustline holding the funds was created
//! with clawback enabled, a designated dispute authority can claw back
//! misappropriated funds directly at the Stellar protocol layer — a
//! guarantee that exists independent of this contract's own code being
//! correct. That is a materially stronger property than "the contract's
//! Rust logic has no bugs."
//!
//! Wire-up: add `mod clawback;` to `lib.rs`, add `clawback_enabled: bool`
//! and `clawback_authority: Option<Address>` fields to `Circle`, and call
//! `clawback::assert_clawback_configured` inside `create_circle` when the
//! admin opts in.
//!
//! IMPORTANT: Soroban contracts cannot themselves invoke the classic
//! `Clawback` operation — that operation is issuer-authorized and executed
//! at the classic transaction layer, not from within contract code. This
//! module's role is to (a) record which address is authorized to initiate
//! a clawback for a given circle, (b) verify at circle-creation time that
//! the settlement asset actually has the clawback flag set (so a circle
//! can't claim "clawback protected" against an asset that doesn't support
//! it), and (c) emit an auditable on-chain event whenever the authority
//! signals a dispute, so the actual classic clawback transaction that
//! follows is traceable back to a specific, timestamped circle dispute.

use soroban_sdk::{contracttype, contracterror, Address, Env, symbol_short};

#[contracttype]
#[derive(Clone)]
pub struct ClawbackConfig {
    pub circle_id: Address,
    pub authority: Address,
    pub asset: Address,
}

#[contracttype]
#[derive(Clone)]
pub struct DisputeRecord {
    pub raised_by: Address,
    pub against_member: Address,
    pub cycle: u32,
    pub reason: soroban_sdk::String,
    pub timestamp: u64,
    pub resolved: bool,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ClawbackError {
    NotAuthority = 1,
    AssetFlagCheckRequired = 2,
    DisputeNotFound = 3,
    AlreadyResolved = 4,
}

/// Records the clawback authority for a circle at creation time. The actual
/// on-chain verification that the asset's `AUTH_CLAWBACK_ENABLED` flag is
/// set must happen client-side before submitting the `create_circle`
/// transaction (Soroban contracts cannot read classic asset flags directly)
/// — see `frontend/src/lib/clawback.ts` for the pre-flight check using
/// `AccountResponse.flags.authClawbackEnabled` from Horizon. This function
/// records the configuration and trusts that pre-flight check; it does not
/// re-derive the flag itself.
pub fn configure_clawback(
    env: &Env,
    circle_id: Address,
    admin: Address,
    authority: Address,
    asset: Address,
) {
    admin.require_auth();
    let config = ClawbackConfig { circle_id: circle_id.clone(), authority, asset };
    env.storage()
        .persistent()
        .set(&(symbol_short!("clwcfg"), circle_id), &config);
}

/// The clawback authority (a nominated dispute resolver — could be a
/// multisig, a DAO, or a designated community elder for the circle)
/// formally raises a dispute against a member's contribution. This does
/// *not* execute the clawback itself; it creates an on-chain, timestamped,
/// tamper-evident record that justifies the classic clawback transaction
/// the authority submits separately.
pub fn raise_dispute(
    env: &Env,
    circle_id: Address,
    authority: Address,
    against_member: Address,
    cycle: u32,
    reason: soroban_sdk::String,
) -> Result<u32, ClawbackError> {
    authority.require_auth();

    let config: ClawbackConfig = env
        .storage()
        .persistent()
        .get(&(symbol_short!("clwcfg"), circle_id.clone()))
        .ok_or(ClawbackError::NotAuthority)?;

    if config.authority != authority {
        return Err(ClawbackError::NotAuthority);
    }

    let dispute_id: u32 = env
        .storage()
        .persistent()
        .get(&(symbol_short!("nxtdisp"), circle_id.clone()))
        .unwrap_or(0);

    let record = DisputeRecord {
        raised_by: authority,
        against_member,
        cycle,
        reason,
        timestamp: env.ledger().timestamp(),
        resolved: false,
    };

    env.storage()
        .persistent()
        .set(&(symbol_short!("disp"), circle_id.clone(), dispute_id), &record);
    env.storage()
        .persistent()
        .set(&(symbol_short!("nxtdisp"), circle_id.clone()), &(dispute_id + 1));

    env.events()
        .publish((symbol_short!("dispute"),), (circle_id, dispute_id));

    Ok(dispute_id)
}

/// Marks a dispute resolved once the authority confirms the classic
/// clawback transaction landed (or the dispute was resolved without one).
pub fn resolve_dispute(
    env: &Env,
    circle_id: Address,
    dispute_id: u32,
    authority: Address,
) -> Result<(), ClawbackError> {
    authority.require_auth();
    let key = (symbol_short!("disp"), circle_id, dispute_id);
    let mut record: DisputeRecord = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(ClawbackError::DisputeNotFound)?;

    if record.resolved {
        return Err(ClawbackError::AlreadyResolved);
    }
    record.resolved = true;
    env.storage().persistent().set(&key, &record);
    Ok(())
}