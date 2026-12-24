// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// mir2hdl/src/cert.rs
//! Phase 1 Granlund-Montgomery Constant Division Certificate Verifier.
//! Rejects any uncertified divisor or out-of-domain dividend at compile time.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivConstCert {
    pub divisor: u64,
    pub max_domain: u64,
    pub preshift: u32,
    pub magic_multiplier: u128,
    pub postshift: u32,
    pub intermediate_bits: u32,
    pub antt_lemma: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertError {
    UncertifiedDivisor { divisor: u64, domain_max: u64 },
    InvalidCertificateMath(String),
}

pub fn verify_div_const_cert(cert: &DivConstCert) -> Result<(), CertError> {
    if cert.divisor == 0 {
        return Err(CertError::InvalidCertificateMath("Divisor cannot be 0".into()));
    }
    if cert.preshift >= 64 {
        return Err(CertError::InvalidCertificateMath("preshift >= 64".into()));
    }
    if cert.postshift >= 128 {
        return Err(CertError::InvalidCertificateMath("postshift >= 128".into()));
    }
    let preshift_factor = 1u64 << cert.preshift;
    if cert.divisor % preshift_factor != 0 {
        return Err(CertError::InvalidCertificateMath("Invalid preshift factor".into()));
    }
    let d_eff = (cert.divisor / preshift_factor) as u128;
    let two_pow_s: u128 = 1u128 << cert.postshift;
    let d_times_m = d_eff
        .checked_mul(cert.magic_multiplier)
        .ok_or_else(|| CertError::InvalidCertificateMath("d_eff * magic overflow".into()))?;
    if d_times_m <= two_pow_s {
        return Err(CertError::InvalidCertificateMath("d_eff * magic <= 2^S".into()));
    }
    let rem = d_times_m - two_pow_s;
    if rem >= d_eff {
        return Err(CertError::InvalidCertificateMath("rem >= d_eff".into()));
    }
    let max_y = (cert.max_domain >> cert.preshift) as u128;
    if max_y
        .checked_mul(rem)
        .ok_or_else(|| CertError::InvalidCertificateMath("err overflow".into()))?
        >= two_pow_s
    {
        return Err(CertError::InvalidCertificateMath("Precision drift at max_domain".into()));
    }
    let max_prod = max_y
        .checked_mul(cert.magic_multiplier)
        .ok_or_else(|| CertError::InvalidCertificateMath("prod overflow".into()))?;
    if cert.intermediate_bits < 128 && max_prod >= (1u128 << cert.intermediate_bits) {
        return Err(CertError::InvalidCertificateMath("Intermediate bit-width overflow".into()));
    }
    Ok(())
}

pub fn lookup_verified_div_cert(divisor: u64, domain_max: u64) -> Result<DivConstCert, CertError> {
    let candidates = [
        DivConstCert {
            divisor: 20,
            max_domain: (1u64 << 44) - 1,
            preshift: 0,
            magic_multiplier: 0x0CCC_CCCC_CCCDu128,
            postshift: 48,
            intermediate_bits: 96,
            antt_lemma: "SpecsAnTT.MirLoweringLemmas.div20_narrow96_exact",
        },
        DivConstCert {
            divisor: 20,
            max_domain: u64::MAX,
            preshift: 2,
            magic_multiplier: 0x3333_3333_3333_3334u128,
            postshift: 64,
            intermediate_bits: 128,
            antt_lemma: "SpecsAnTT.MirLoweringLemmas.div20_full_u64_exact",
        },
        DivConstCert {
            divisor: 100,
            max_domain: (1u64 << 44) - 1,
            preshift: 2,
            magic_multiplier: 0x0A3D_70A3_D70Bu128,
            postshift: 48,
            intermediate_bits: 96,
            antt_lemma: "SpecsAnTT.MirLoweringLemmas.div100_narrow96_exact",
        },
    ];
    for cert in candidates {
        if cert.divisor == divisor && domain_max <= cert.max_domain {
            verify_div_const_cert(&cert)?;
            return Ok(cert);
        }
    }
    Err(CertError::UncertifiedDivisor { divisor, domain_max })
}
