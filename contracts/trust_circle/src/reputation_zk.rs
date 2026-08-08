//! Private reputation proofs using Protocol 25 ZK primitives.
//!
//! STATUS: Roadmap / scaffolded, not production-complete. This module
//! defines the contract-facing interface and storage shape so the rest of
//! the codebase (frontend, docs, SDKs) can build against a stable API while
//! the actual proof circuit is developed and audited separately. Do not
//! wire `verify_reputation_proof` into `join_circle` or `vouch` gating
//! until the circuit has been reviewed — a broken verifier is worse than no
//! privacy feature at all, since it would let anyone claim any reputation
//! tier.
//!
//! Why this exists: Nigerian and other diaspora savings groups are
//! culturally sensitive about revealing exact contribution history to
//! strangers joining a new circle. This lets a member prove
//! "reputation >= threshold" without revealing the exact score or their
//! full contribution history, using Protocol 25's BLS12-381 support.
//!
//! Wire-up (once the circuit is audited): add `mod reputation_zk;` to
//! `lib.rs` and expose `verify_reputation_proof` as a
//! `#[contractimpl]` read function on `TrustCircleContract`.

use soroban_sdk::{contracttype, contracterror, Address, BytesN, Env, Bytes};

#[contracttype]
#[derive(Clone)]
pub struct ReputationProof {
    /// Groth16 (or equivalent) proof bytes over BLS12-381, produced
    /// off-chain by the member from their private reputation score and a
    /// public threshold.
    pub proof: Bytes,
    /// Public inputs: the threshold being proven against, and a nonce to
    /// prevent proof replay across circles.
    pub threshold: u32,
    pub nonce: BytesN<32>,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ZkError {
    NotImplemented = 1,
    InvalidProof = 2,
    NonceAlreadyUsed = 3,
}

/// Verifies that `proof` demonstrates the prover's real (private)
/// reputation score is `>= threshold`, without revealing the score itself.
///
/// TODO (tracked roadmap item, not yet implemented): integrate Protocol
/// 25's BLS12-381 host functions once the circuit is finalized. Returns
/// `NotImplemented` unconditionally until then — this function is safe to
/// call today but always fails closed rather than silently approving
/// unverified proofs.
pub fn verify_reputation_proof(
    _env: &Env,
    _prover: Address,
    _proof: ReputationProof,
) -> Result<bool, ZkError> {
    Err(ZkError::NotImplemented)
}
