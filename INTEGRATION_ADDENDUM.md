# New feature modules — integration guide

This file walks through wiring the five new modules in
`contracts/trust_circle/src/` into the existing `lib.rs`. Each module file
also has its own header comment with the same instructions, repeated here
so there's one place that shows all five changes together.

## 1. Add the module declarations

At the top of `contracts/trust_circle/src/lib.rs`, alongside the existing
`mod test;`:

```rust
mod multi_asset;
mod sdp_onboarding;
mod oracle;
mod clawback;
mod reputation_zk;
```

## 2. Extend the `Circle` struct

```rust
#[contracttype]
#[derive(Clone)]
pub struct Circle {
    // ...existing fields...
    pub payout_asset: Address,                          // feature 1
    pub denomination: oracle::Denomination,              // feature 3
    pub denominated_amount: i128,                        // feature 3
    pub clawback_enabled: bool,                           // feature 5
    pub clawback_authority: Option<Address>,               // feature 5
}
```

## 3. New `#[contractimpl]` entry points

Add these to the `impl TrustCircleContract` block, each delegating to the
corresponding module:

```rust
// Feature 1 — multi-asset contributions
pub fn set_contribution_asset(env: Env, member: Address, asset: Address) {
    multi_asset::set_contribution_asset(&env, member, asset)
}

pub fn contribute_multi_asset(
    env: Env, member: Address, cycle: u32, source_asset: Address,
    source_amount: i128, settled_amount: i128, min_dest_amount: i128,
) -> Result<multi_asset::AssetContribution, multi_asset::MultiAssetError> {
    multi_asset::record_path_payment_contribution(
        &env, member, cycle, source_asset, source_amount, settled_amount, min_dest_amount,
    )
}

// Feature 2 — SDP offline onboarding
pub fn add_offchain_member(
    env: Env, admin: Address, circle_admin: Address,
    phone_hash: BytesN<32>, rotation_slot: u32,
) -> Result<(), sdp_onboarding::SdpError> {
    sdp_onboarding::add_offchain_member(&env, admin, circle_admin, phone_hash, rotation_slot)
}

pub fn claim_membership(
    env: Env, phone_hash: BytesN<32>, new_address: Address, sdp_proof: Bytes,
) -> Result<(), sdp_onboarding::SdpError> {
    sdp_onboarding::claim_membership(&env, phone_hash, new_address, sdp_proof)
}

// Feature 3 — Reflector oracle for NGN/GHS/KES denomination
pub fn required_usdc_amount(
    env: Env, reflector_contract: Address,
    denomination: oracle::Denomination, denominated_amount: i128,
) -> Result<i128, oracle::OracleError> {
    oracle::required_usdc_amount(&env, &reflector_contract, denomination, denominated_amount)
}

// Feature 5 — clawback dispute resolution
pub fn configure_clawback(
    env: Env, circle_id: Address, admin: Address, authority: Address, asset: Address,
) {
    clawback::configure_clawback(&env, circle_id, admin, authority, asset)
}

pub fn raise_dispute(
    env: Env, circle_id: Address, authority: Address,
    against_member: Address, cycle: u32, reason: String,
) -> Result<u32, clawback::ClawbackError> {
    clawback::raise_dispute(&env, circle_id, authority, against_member, cycle, reason)
}
```

## 4. Feature 4 (SEP-6 / SEP-24 anchor ramp) has no contract changes

Fiat on/off-ramping happens entirely off-chain between the frontend and the
anchor (MoneyGram, Cowrie, etc.) via the SEP-24 interactive flow. The
member's wallet ends up holding USDC exactly as it does today; the contract
never needs to know the funds originated from a bank transfer. See
`frontend/src/lib/anchor.ts`.

## 5. Feature 6 (ZK reputation) is intentionally not wired in yet

`reputation_zk::verify_reputation_proof` always returns
`Err(ZkError::NotImplemented)`. Do not call it from `join_circle` or
`vouch` until the underlying circuit is built and independently reviewed —
it's included now so the interface shape is stable for the frontend and
SDKs to build against, and so the grant application can point to a
concrete, scoped roadmap item rather than a vague aspiration.

## 6. Tests

Each new module ships with its own `#[cfg(test)]` unit tests colocated in
the file (see `multi_asset.rs` for the pattern). Add integration tests to
`contracts/trust_circle/src/test.rs` once the entry points above are wired
in, following the existing `setup_env()` helper pattern.
