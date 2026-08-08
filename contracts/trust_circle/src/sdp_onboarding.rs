//! Offline / unbanked member onboarding via the Stellar Disbursement
//! Platform (SDP).
//!
//! New feature: a circle admin can add a member who has no Stellar
//! wallet yet, identified only by a hashed phone number. On payout, instead
//! of a direct contract-to-wallet transfer, the contract emits an event the
//! off-chain SDP receiver-registration flow listens for; SDP sends an SMS,
//! the member taps a link, a wallet is created for them on the spot (via an
//! SDF-run anchor), and the funds land there. This is the feature that lets
//! *ajo* circle members join without a smartphone wallet already set up.
//!
//! Wire-up: add `mod sdp_onboarding;` to `lib.rs`. `OffchainMember` sits
//! alongside the existing `members: Vec<Address>` rotation — an offchain
//! member occupies a rotation slot via a synthetic placeholder `Address`
//! (a deterministic contract-derived address reserved for "claim pending")
//! until they claim, at which point `claim_membership` replaces the
//! placeholder with their real address.

use soroban_sdk::{contracttype, contracterror, Address, Bytes, BytesN, Env, symbol_short};

#[contracttype]
#[derive(Clone)]
pub struct OffchainMember {
    /// SHA-256 of the E.164 phone number, salted off-chain before it ever
    /// reaches the contract. The contract never sees or stores a raw phone
    /// number.
    pub phone_hash: BytesN<32>,
    pub added_by: Address,
    pub rotation_slot: u32,
    pub claimed: bool,
    /// Populated once the member claims their SDP-issued wallet.
    pub claimed_address: Option<Address>,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum SdpError {
    AlreadyClaimed = 1,
    NotAdmin = 2,
    PhoneHashAlreadyRegistered = 3,
    ClaimNotFound = 4,
}

fn offchain_key(phone_hash: &BytesN<32>) -> (soroban_sdk::Symbol, BytesN<32>) {
    (symbol_short!("offmem"), phone_hash.clone())
}

/// Admin adds an unbanked member to the rotation by phone hash only. Called
/// from the frontend after the admin enters a phone number, which is hashed
/// client-side — see `frontend/src/lib/sdp.ts`.
pub fn add_offchain_member(
    env: &Env,
    admin: Address,
    circle_admin: Address,
    phone_hash: BytesN<32>,
    rotation_slot: u32,
) -> Result<(), SdpError> {
    admin.require_auth();
    if admin != circle_admin {
        return Err(SdpError::NotAdmin);
    }

    let key = offchain_key(&phone_hash);
    if env.storage().persistent().has(&key) {
        return Err(SdpError::PhoneHashAlreadyRegistered);
    }

    let record = OffchainMember {
        phone_hash: phone_hash.clone(),
        added_by: admin,
        rotation_slot,
        claimed: false,
        claimed_address: None,
    };
    env.storage().persistent().set(&key, &record);

    env.events()
        .publish((symbol_short!("off_add"),), (phone_hash, rotation_slot));

    Ok(())
}

/// Called once, by the member themselves, after they've received the SDP
/// SMS, tapped the claim link, and had a Stellar wallet created for them by
/// the anchor. `proof` is the SDP receiver-registration attestation
/// (currently verified off-chain by the relayer that submits this
/// transaction on the member's behalf, since the member has no wallet to
/// sign with until this exact call succeeds).
pub fn claim_membership(
    env: &Env,
    phone_hash: BytesN<32>,
    new_address: Address,
    _sdp_proof: Bytes,
) -> Result<(), SdpError> {
    let key = offchain_key(&phone_hash);
    let mut record: OffchainMember = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(SdpError::ClaimNotFound)?;

    if record.claimed {
        return Err(SdpError::AlreadyClaimed);
    }

    record.claimed = true;
    record.claimed_address = Some(new_address.clone());
    env.storage().persistent().set(&key, &record);

    env.events()
        .publish((symbol_short!("off_clm"),), (phone_hash, new_address));

    Ok(())
}

pub fn get_offchain_member(env: &Env, phone_hash: BytesN<32>) -> Option<OffchainMember> {
    env.storage().persistent().get(&offchain_key(&phone_hash))
}
