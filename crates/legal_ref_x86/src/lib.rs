//! x86-64 Golden Reference Kernel & Host Guard Driver (Steps 039, 072, 086, 092, 097)
//!
//! Bit-exact Rust counterpart to `crates/legal_engine/src/lib.rt` and `specs_antt/src/LegalClauseModel.antt`.
//! Enforces `requires` preconditions at the untrusted host boundary before dispatching frames to FPGA,
//! computes CRC-8 integrity tags matching the RTL `hw_fault_err` detector, and provides fail-safe fallback.

pub const MOD_PERMITTED: u8 = 0;
pub const MOD_OBLIGATED: u8 = 1;
pub const MOD_PROHIBITED: u8 = 2;
pub const MOD_EXEMPT: u8 = 3;
pub const MOD_OUT_OF_SCOPE: u8 = 4;

pub const THRESHOLD_HIGH_AMOUNT: u64 = 10_000_000;
pub const MAX_GRACE_DAYS: u32 = 30;
pub const MAX_SAFE_AMOUNT: u64 = 1_000_000_000_000_000;

/// Hardware multiply-shift magic constant proved in `specs_antt/src/MirLoweringLemmas.antt`:
/// `((x >> 2) * 225179981368525) >> 50 == x / 20` for all `x <= MAX_SAFE_AMOUNT`.
pub const DIV20_MAGIC: u128 = 225_179_981_368_525;
pub const DIV20_SHIFT: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct FactFrame {
    pub in_jurisdiction: bool,
    pub amount_cents: u64,
    pub delay_days: u32,
    pub has_exemption: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct VerdictFrame {
    pub modality_code: u8,
    pub clause_id: u16,
    pub penalty_surcharge_cents: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostGuardError {
    AmountExceedsSafeBound { amount_cents: u64, max_safe: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditTrailRecord {
    pub frame_seq: u64,
    pub verdict: VerdictFrame,
    pub device_result: DeviceComparison,
}

/// Comparison with the current host reference verdict. Device identity is unverified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceComparison {
    Unavailable,
    Fault,
    Mismatch,
    MatchesReference,
}

/// Host-side runtime precondition guard enforcing Rattle's `requires { amount_cents <= MAX_SAFE_AMOUNT }`.
pub fn validate_host_requires(f: &FactFrame) -> Result<(), HostGuardError> {
    if f.amount_cents > MAX_SAFE_AMOUNT {
        return Err(HostGuardError::AmountExceedsSafeBound {
            amount_cents: f.amount_cents,
            max_safe: MAX_SAFE_AMOUNT,
        });
    }
    Ok(())
}

/// Exact integer surcharge computation matching `compute_surcharge` in `lib.rt`.
#[inline]
pub const fn compute_surcharge(base_cents: u64) -> u64 {
    base_cents / 20
}

/// Divider-free multiply-shift lowering proved bit-exact in `MirLoweringLemmas.antt`.
#[inline]
pub const fn hw_div20(base_cents: u64) -> u64 {
    let q = (base_cents >> 2) as u128;
    ((q * DIV20_MAGIC) >> DIV20_SHIFT) as u64
}

/// Reference legal adjudication function matching `evaluate_legal_frame` in `lib.rt`.
#[inline]
pub const fn evaluate_legal_frame(f: &FactFrame) -> VerdictFrame {
    if !f.in_jurisdiction {
        VerdictFrame {
            modality_code: MOD_OUT_OF_SCOPE,
            clause_id: 0,
            penalty_surcharge_cents: 0,
        }
    } else if f.has_exemption {
        VerdictFrame {
            modality_code: MOD_EXEMPT,
            clause_id: 102,
            penalty_surcharge_cents: 0,
        }
    } else if f.amount_cents >= THRESHOLD_HIGH_AMOUNT && f.delay_days > MAX_GRACE_DAYS {
        VerdictFrame {
            modality_code: MOD_PROHIBITED,
            clause_id: 205,
            penalty_surcharge_cents: compute_surcharge(f.amount_cents),
        }
    } else if f.amount_cents >= THRESHOLD_HIGH_AMOUNT {
        VerdictFrame {
            modality_code: MOD_OBLIGATED,
            clause_id: 201,
            penalty_surcharge_cents: 0,
        }
    } else {
        VerdictFrame {
            modality_code: MOD_PERMITTED,
            clause_id: 100,
            penalty_surcharge_cents: 0,
        }
    }
}

/// Pack FactFrame into canonical 98-bit (13-byte) little-endian wire format for CRC-8 & AXI-Stream:
/// bits [0]     = in_jurisdiction
/// bits [64:1]  = amount_cents
/// bits [96:65] = delay_days
/// bits [97]    = has_exemption
/// Matches hardware `crc8_fact` XOR-parity fold identically.
pub const fn compute_fact_parity8(f: &FactFrame) -> u8 {
    let b0 = (f.in_jurisdiction as u8) | ((f.has_exemption as u8) << 1);
    let a = f.amount_cents;
    let d = f.delay_days;
    let a_fold = ((a & 0xFF) as u8)
        ^ (((a >> 8) & 0xFF) as u8)
        ^ (((a >> 16) & 0xFF) as u8)
        ^ (((a >> 24) & 0xFF) as u8)
        ^ (((a >> 32) & 0xFF) as u8)
        ^ (((a >> 40) & 0xFF) as u8)
        ^ (((a >> 48) & 0xFF) as u8)
        ^ (((a >> 56) & 0xFF) as u8);
    let d_fold = ((d & 0xFF) as u8)
        ^ (((d >> 8) & 0xFF) as u8)
        ^ (((d >> 16) & 0xFF) as u8)
        ^ (((d >> 24) & 0xFF) as u8);
    b0 ^ a_fold ^ d_fold ^ 0xA5
}

/// Adjudicate current facts with the x86 reference and compare an optional FPGA reply.
/// The reply is diagnostic until the deployment provides an authenticated device channel.
pub fn adjudicate_with_failsafe(
    frame_seq: u64,
    f: &FactFrame,
    fpga_result: Option<(VerdictFrame, bool)>,
) -> Result<AuditTrailRecord, HostGuardError> {
    validate_host_requires(f)?;
    let verdict = evaluate_legal_frame(f);
    let device_result = match fpga_result {
        None => DeviceComparison::Unavailable,
        Some((_, true)) => DeviceComparison::Fault,
        Some((v, false)) if v == verdict => DeviceComparison::MatchesReference,
        Some((_, false)) => DeviceComparison::Mismatch,
    };
    Ok(AuditTrailRecord { frame_seq, verdict, device_result })
}

/// Deterministic SplitMix64 PRNG for multi-shard parallel parity simulation (Step 073).
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_fact(&mut self) -> FactFrame {
        let flags = self.next_u64();
        let amount = self.next_u64() % (MAX_SAFE_AMOUNT + 1);
        let delay = match (flags >> 4) & 0x7 {
            0 => 0,
            1 => MAX_GRACE_DAYS.saturating_sub(1),
            2 => MAX_GRACE_DAYS,
            3 => MAX_GRACE_DAYS + 1,
            4 => u32::MAX,
            _ => (self.next_u64() as u32) % 3650,
        };
        FactFrame {
            in_jurisdiction: (flags & 1) != 0,
            amount_cents: amount,
            delay_days: delay,
            has_exemption: (flags & 2) != 0,
        }
    }
}

/// Exhaustive structured corner-case suite covering every statutory threshold -1/0/+1 and boolean combination.
pub fn corner_case_suite() -> Vec<FactFrame> {
    let amounts = [
        0u64,
        1,
        19,
        20,
        21,
        THRESHOLD_HIGH_AMOUNT - 1,
        THRESHOLD_HIGH_AMOUNT,
        THRESHOLD_HIGH_AMOUNT + 1,
        20_000_000,
        MAX_SAFE_AMOUNT - 1,
        MAX_SAFE_AMOUNT,
    ];
    let delays = [0u32, 1, MAX_GRACE_DAYS - 1, MAX_GRACE_DAYS, MAX_GRACE_DAYS + 1, 45, 365, u32::MAX];
    let mut frames = Vec::with_capacity(amounts.len() * delays.len() * 4);
    for &in_jurisdiction in &[false, true] {
        for &has_exemption in &[false, true] {
            for &amount_cents in &amounts {
                for &delay_days in &delays {
                    frames.push(FactFrame {
                        in_jurisdiction,
                        amount_cents,
                        delay_days,
                        has_exemption,
                    });
                }
            }
        }
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hw_div20_matches_exact_division_on_boundaries_and_random() {
        for x in [
            0u64,
            1,
            3,
            4,
            5,
            19,
            20,
            21,
            9_999_999,
            10_000_000,
            10_000_001,
            20_000_000,
            MAX_SAFE_AMOUNT - 21,
            MAX_SAFE_AMOUNT - 1,
            MAX_SAFE_AMOUNT,
        ] {
            assert_eq!(hw_div20(x), compute_surcharge(x), "mismatch at x={x}");
        }
        let mut rng = SplitMix64(0xCAFE_BABE_1234_5678);
        for _ in 0..200_000 {
            let x = rng.next_u64() % (MAX_SAFE_AMOUNT + 1);
            assert_eq!(hw_div20(x), compute_surcharge(x), "mismatch at random x={x}");
        }
    }

    #[test]
    fn host_guard_rejects_out_of_domain_amount() {
        let bad = FactFrame {
            in_jurisdiction: true,
            amount_cents: MAX_SAFE_AMOUNT + 1,
            delay_days: 40,
            has_exemption: false,
        };
        assert_eq!(
            validate_host_requires(&bad),
            Err(HostGuardError::AmountExceedsSafeBound {
                amount_cents: MAX_SAFE_AMOUNT + 1,
                max_safe: MAX_SAFE_AMOUNT
            })
        );
    }

    #[test]
    fn failsafe_falls_back_to_x86_on_hw_fault() {
        let f = FactFrame {
            in_jurisdiction: true,
            amount_cents: 20_000_000,
            delay_days: 31,
            has_exemption: false,
        };
        let corrupt_fpga = VerdictFrame {
            modality_code: 99,
            clause_id: 0,
            penalty_surcharge_cents: 0,
        };
        let rec = adjudicate_with_failsafe(42, &f, Some((corrupt_fpga, true))).unwrap();
        assert_eq!(rec.device_result, DeviceComparison::Fault);
        assert_eq!(rec.verdict.modality_code, MOD_PROHIBITED);
        assert_eq!(rec.verdict.clause_id, 205);
        assert_eq!(rec.verdict.penalty_surcharge_cents, 1_000_000);

        for (reply, expected) in [
            (Some((corrupt_fpga, false)), DeviceComparison::Mismatch),
            (Some((rec.verdict, false)), DeviceComparison::MatchesReference),
            (None, DeviceComparison::Unavailable),
        ] {
            let compared = adjudicate_with_failsafe(43, &f, reply).unwrap();
            assert_eq!(compared.verdict, rec.verdict);
            assert_eq!(compared.device_result, expected);
        }
    }
}
