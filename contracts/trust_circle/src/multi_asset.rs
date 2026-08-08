//! Multi-asset contributions via Stellar path payments.
//!
//! New feature: members contribute in any Stellar asset (XLM, USDC, EURC,
//! NGNC, ...) and the recipient is paid out in their own preferred asset.
//! Conversion happens through Stellar's built-in DEX via a path payment
//! operation, which is why this is only cheap and atomic on Stellar — an
//! EVM chain would need a DEX aggregator contract and multiple hops to do
//! the same thing.
//!
//! Wire-up: add `mod multi_asset;` to `lib.rs`, add the two new fields to
//! `Circle` and `Member` (see comments below), and call
//! `multi_asset::contribute_with_asset` from a new `#[contractimpl]` fn on
//! `TrustCircleContract` instead of / alongside the existing `contribute`.

use soroban_sdk::{contracttype, contracterror, Address, Env, Symbol, symbol_short};

/// Add this field to the existing `Circle` struct:
///   pub payout_asset: Address,   // asset code contract the recipient wants paid in
///
/// Add this field to wherever a member's preference is stored (or introduce
/// a `Map<Address, Address>` keyed by member -> preferred contribution asset):
///   ContributionAsset(Address) -> Address
#[contracttype]
#[derive(Clone)]
pub struct AssetContribution {
    pub member: Address,
    pub cycle: u32,
    pub source_asset: Address,
    pub source_amount: i128,
    /// Amount actually credited in the circle's settlement asset (e.g. USDC)
    /// after the path payment executed. Stored so `get_circle` and off-chain
    /// indexers can reconcile FX movement transparently.
    pub settled_amount: i128,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum MultiAssetError {
    PathPaymentSlippageExceeded = 1,
    UnsupportedSourceAsset = 2,
    ZeroAmount = 3,
}

const CONTRIB_ASSET: Symbol = symbol_short!("ctrbastst");

/// Records a member's preferred contribution asset. Called once at join
/// time, or any time before a contribution window if the member wants to
/// switch (e.g. paid in NGNC one month, USDC the next).
pub fn set_contribution_asset(env: &Env, member: Address, asset: Address) {
    member.require_auth();
    env.storage()
        .persistent()
        .set(&(CONTRIB_ASSET, member), &asset);
}

pub fn get_contribution_asset(env: &Env, member: &Address, default_asset: &Address) -> Address {
    env.storage()
        .persistent()
        .get(&(CONTRIB_ASSET, member.clone()))
        .unwrap_or_else(|| default_asset.clone())
}

/// Executes a member's contribution using a Stellar path payment so the
/// member can hold `source_asset` (e.g. NGNC) while the circle's escrow
/// balance stays denominated in `settlement_asset` (e.g. USDC).
///
/// `min_dest_amount` is the slippage floor the caller computed off-chain
/// from the current DEX rate (typically fetched from Reflector — see
/// `oracle.rs`) and passed in as part of the transaction. This protects the
/// member from a stale quote being executed against a moved market.
///
/// NOTE: Soroban contracts cannot invoke classic Stellar operations (like
/// `PathPaymentStrictReceive`) directly from within `#[contractimpl]` code —
/// path payments are built and signed client-side as a *separate operation
/// in the same transaction* as the `contribute` invocation, using the
/// classic Stellar SDK. This module's job is to record and validate the
/// *result* of that path payment against the circle's expected amount; the
/// actual DEX routing happens at the transaction/XDR level. See
/// `frontend/src/lib/multiAsset.ts` for the client-side transaction builder,
/// and `INTEGRATION.md` in the documents repo for the full flow diagram.
pub fn record_path_payment_contribution(
    env: &Env,
    member: Address,
    cycle: u32,
    source_asset: Address,
    source_amount: i128,
    settled_amount: i128,
    min_dest_amount: i128,
) -> Result<AssetContribution, MultiAssetError> {
    member.require_auth();

    if source_amount <= 0 || settled_amount <= 0 {
        return Err(MultiAssetError::ZeroAmount);
    }
    if settled_amount < min_dest_amount {
        return Err(MultiAssetError::PathPaymentSlippageExceeded);
    }

    let record = AssetContribution {
        member: member.clone(),
        cycle,
        source_asset,
        source_amount,
        settled_amount,
    };

    env.storage()
        .persistent()
        .set(&(symbol_short!("astctrb"), member, cycle), &record);

    env.events()
        .publish((symbol_short!("mlt_ctrb"),), (record.member.clone(), cycle, settled_amount));

    Ok(record)
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::Address as _;

    #[test]
    fn slippage_below_floor_is_rejected() {
        let env = Env::default();
        env.mock_all_auths();
        let member = Address::generate(&env);
        let asset = Address::generate(&env);

        let result = record_path_payment_contribution(
            &env, member, 1, asset, 10_000_000, 9_000_000, 9_500_000,
        );
        assert_eq!(result.unwrap_err(), MultiAssetError::PathPaymentSlippageExceeded);
    }
}
