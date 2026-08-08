//! Reflector oracle integration for local-currency-denominated circles.
//!
//! New feature: a circle can be denominated in NGN, GHS, or KES instead
//! of raw USDC, so members think in the currency they actually budget in
//! ("₦10,000 a week") while the contract still escrows and settles in
//! USDC. The conversion rate is read on-chain from Reflector, Stellar's
//! native oracle network, at each contribution window — not hardcoded and
//! not trusted from an off-chain API call.
//!
//! Wire-up: add `mod oracle;` to `lib.rs`, add `denomination: Denomination`
//! and `denominated_amount: i128` fields to `Circle`, and call
//! `oracle::required_usdc_amount` inside `contribute` before transferring
//! when `denomination != Denomination::Usdc`.
//!
//! Reflector's on-chain contract interface (see
//! https://reflector.network) exposes a `lastprice(asset) -> Option<PriceData>`
//! read function. This module wraps that call behind a typed interface and
//! adds the staleness check that makes using an oracle safe: if the last
//! update is older than `MAX_PRICE_AGE_SECS`, contributions in that
//! denomination are rejected rather than settled against a stale rate.

use soroban_sdk::{contractclient, contracttype, contracterror, Address, Env, Symbol, symbol_short};

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Denomination {
    Usdc,
    Ngn,
    Ghs,
    Kes,
}

impl Denomination {
    pub fn reflector_symbol(&self) -> Symbol {
        // Reflector base/quote asset codes as published in its price feed
        // registry for the Stellar Public Global Network. See the Reflector
        // docs for the authoritative, current list of supported symbols.
        match self {
            Denomination::Usdc => symbol_short!("USDC"),
            Denomination::Ngn => symbol_short!("NGN"),
            Denomination::Ghs => symbol_short!("GHS"),
            Denomination::Kes => symbol_short!("KES"),
        }
    }
}

#[contracttype]
#[derive(Clone, Debug)]
pub struct PriceData {
    /// Price of 1 unit of the quote currency in USDC, scaled by 10^decimals.
    pub price: i128,
    pub decimals: u32,
    pub timestamp: u64,
}

/// Minimal client interface for the deployed Reflector price oracle
/// contract. The real Reflector contract exposes considerably more (TWAP,
/// cross rates, multiple feed sources); this is the subset Trust Circles
/// needs.
#[contractclient(name = "ReflectorClient")]
pub trait ReflectorOracleInterface {
    fn lastprice(env: Env, asset: Symbol) -> Option<PriceData>;
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum OracleError {
    PriceUnavailable = 1,
    PriceStale = 2,
    InvalidDenomination = 3,
}

/// Reject any Reflector quote older than this. 5 minutes is generous enough
/// to avoid false rejections on a slow contribution submission, tight
/// enough that no meaningful FX movement is missed for a weekly-cadence
/// savings circle.
const MAX_PRICE_AGE_SECS: u64 = 300;

/// Given a circle's NGN/GHS/KES-denominated target amount, returns the
/// exact USDC amount (in stroops) the member must contribute right now,
/// using the freshest Reflector rate.
pub fn required_usdc_amount(
    env: &Env,
    reflector_contract: &Address,
    denomination: Denomination,
    denominated_amount: i128,
) -> Result<i128, OracleError> {
    if denomination == Denomination::Usdc {
        return Ok(denominated_amount);
    }

    let client = ReflectorClient::new(env, reflector_contract);
    let quote = client
        .lastprice(&denomination.reflector_symbol())
        .ok_or(OracleError::PriceUnavailable)?;

    let now = env.ledger().timestamp();
    if now.saturating_sub(quote.timestamp) > MAX_PRICE_AGE_SECS {
        return Err(OracleError::PriceStale);
    }

    // denominated_amount (e.g. NGN cents) * price (USDC per unit, scaled)
    // / 10^decimals -> USDC stroops
    let scale = 10i128.pow(quote.decimals);
    let usdc_amount = denominated_amount
        .checked_mul(quote.price)
        .and_then(|v| v.checked_div(scale))
        .ok_or(OracleError::InvalidDenomination)?;

    Ok(usdc_amount)
}