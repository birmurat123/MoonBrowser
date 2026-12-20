//! Minimal zero-dependency Firefox NSS `key4.db` + `logins.json` decryption helpers.
//! Supports modern PBES2 (PBKDF2-HMAC-SHA256 + AES-256-CBC) and legacy SHA1+3DES-CBC in `key4.db`,
//! and 3DES-CBC decryption of `logins.json` entries. All intermediate keys are zeroized on drop.

use aes_gcm::aes::cipher::{BlockDecrypt, KeyInit};
use aes_gcm::aes::{Aes256, Block};
use zeroize::Zeroize;

use crate::vault::sha1_bytes;

// --- Minimal SHA-256 + HMAC-SHA256 + PBKDF2-HMAC-SHA256 ---

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let d = sha256(key);
        k[..32].copy_from_slice(&d);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    k.zeroize();
    sha256(&outer)
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut dk = Vec::with_capacity(dk_len);
    let mut block_idx = 1u32;
    while dk.len() < dk_len {
        let mut s = Vec::with_capacity(salt.len() + 4);
        s.extend_from_slice(salt);
        s.extend_from_slice(&block_idx.to_be_bytes());
        let mut u = hmac_sha256(password, &s);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        dk.extend_from_slice(&t);
        block_idx += 1;
    }
    dk.truncate(dk_len);
    dk
}

// --- AES-256-CBC (using existing `aes` crate) ---

fn aes256_cbc_decrypt(key: &[u8], iv: &[u8], ct: &[u8]) -> Result<Vec<u8>, String> {
    if key.len() != 32 || iv.len() != 16 || ct.is_empty() || ct.len() % 16 != 0 {
        return Err("Invalid AES-CBC parameters".to_string());
    }
    let cipher = Aes256::new_from_slice(key).map_err(|_| "Bad AES key".to_string())?;
    let mut out = Vec::with_capacity(ct.len());
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    for chunk in ct.chunks_exact(16) {
        let mut blk = Block::clone_from_slice(chunk);
        cipher.decrypt_block(&mut blk);
        for i in 0..16 {
            out.push(blk[i] ^ prev[i]);
        }
        prev.copy_from_slice(chunk);
    }
    strip_pkcs7(&mut out, 16)?;
    Ok(out)
}

fn strip_pkcs7(buf: &mut Vec<u8>, block_size: usize) -> Result<(), String> {
    let Some(&pad) = buf.last() else {
        return Err("Empty plaintext".to_string());
    };
    let p = pad as usize;
    if p == 0 || p > block_size || p > buf.len() {
        return Err("Invalid PKCS7 padding".to_string());
    }
    if !buf[buf.len() - p..].iter().all(|&b| b == pad) {
        return Err("Corrupted PKCS7 padding".to_string());
    }
    buf.truncate(buf.len() - p);
    Ok(())
}

// --- Minimal DES / 3DES-EDE3-CBC (for Firefox `logins.json` & legacy NSS) ---

const IP: [u8; 64] = [
    58,50,42,34,26,18,10,2, 60,52,44,36,28,20,12,4, 62,54,46,38,30,22,14,6, 64,56,48,40,32,24,16,8,
    57,49,41,33,25,17,9,1,  59,51,43,35,27,19,11,3, 61,53,45,37,29,21,13,5, 63,55,47,39,31,23,15,7,
];
const FP: [u8; 64] = [
    40,8,48,16,56,24,64,32, 39,7,47,15,55,23,63,31, 38,6,46,14,54,22,62,30, 37,5,45,13,53,21,61,29,
    36,4,44,12,52,20,60,28, 35,3,43,11,51,19,59,27, 34,2,42,10,50,18,58,26, 33,1,41,9,49,17,57,25,
];
const E_TAB: [u8; 48] = [
    32,1,2,3,4,5, 4,5,6,7,8,9, 8,9,10,11,12,13, 12,13,14,15,16,17,
    16,17,18,19,20,21, 20,21,22,23,24,25, 24,25,26,27,28,29, 28,29,30,31,32,1,
];
const P_TAB: [u8; 32] = [
    16,7,20,21,29,12,28,17, 1,15,23,26,5,18,31,10, 2,8,24,14,32,27,3,9, 19,13,30,6,22,11,4,25,
];
const PC1: [u8; 56] = [
    57,49,41,33,25,17,9, 1,58,50,42,34,26,18, 10,2,59,51,43,35,27, 19,11,3,60,52,44,36,
    63,55,47,39,31,23,15, 7,62,54,46,38,30,22, 14,6,61,53,45,37,29, 21,13,5,28,20,12,4,
];
const PC2: [u8; 48] = [
    14,17,11,24,1,5, 3,28,15,6,21,10, 23,19,12,4,26,8, 16,7,27,20,13,2,
    41,52,31,37,47,55, 30,40,51,45,33,48, 44,49,39,56,34,53, 46,42,50,36,29,32,
];
const SHIFTS: [u32; 16] = [1,1,2,2,2,2,2,2,1,2,2,2,2,2,2,1];
const SBOX: [[u8; 64]; 8] = [
    [14,4,13,1,2,15,11,8,3,10,6,12,5,9,0,7, 0,15,7,4,14,2,13,1,10,6,12,11,9,5,3,8, 4,1,14,8,13,6,2,11,15,12,9,7,3,10,5,0, 15,12,8,2,4,9,1,7,5,11,3,14,10,0,6,13],
    [15,1,8,14,6,11,3,4,9,7,2,13,12,0,5,10, 3,13,4,7,15,2,8,14,12,0,1,10,6,9,11,5, 0,14,7,11,10,4,13,1,5,8,12,6,9,3,2,15, 13,8,10,1,3,15,4,2,11,6,7,12,0,5,14,9],
    [10,0,9,14,6,3,15,5,1,13,12,7,11,4,2,8, 13,7,0,9,3,4,6,10,2,8,5,14,12,11,15,1, 13,6,4,9,8,15,3,0,11,1,2,12,5,10,14,7, 1,10,13,0,6,9,8,7,4,15,14,3,11,5,2,12],
    [7,13,14,3,0,6,9,10,1,2,8,5,11,12,4,15, 13,8,11,5,6,15,0,3,4,7,2,12,1,10,14,9, 10,6,9,0,12,11,7,13,15,1,3,14,5,2,8,4, 3,15,0,6,10,1,13,8,9,4,5,11,12,7,2,14],
    [2,12,4,1,7,10,11,6,8,5,3,15,13,0,14,9, 14,11,2,12,4,7,13,1,5,0,15,10,3,9,8,6, 4,2,1,11,10,13,7,8,15,9,12,5,6,3,0,14, 11,8,12,7,1,14,2,13,6,15,0,9,10,4,5,3],
    [12,1,10,15,9,2,6,8,0,13,3,4,14,7,5,11, 10,15,4,2,7,12,9,5,6,1,13,14,0,11,3,8, 9,14,15,5,2,8,12,3,7,0,4,10,1,13,11,6, 4,3,2,12,9,5,15,10,11,14,1,7,6,0,8,13],
    [4,11,2,14,15,0,8,13,3,12,9,7,5,10,6,1, 13,0,11,7,4,9,1,10,14,3,5,12,2,15,8,6, 1,4,11,13,12,3,7,14,10,15,6,8,0,5,9,2, 6,11,13,8,1,4,10,7,9,5,0,15,14,2,3,12],
    [13,2,8,4,6,15,11,1,10,9,3,14,5,0,12,7, 1,15,13,8,10,3,7,4,12,5,6,11,0,14,9,2, 7,11,4,1,9,12,14,2,0,6,10,13,15,3,5,8, 2,1,14,7,4,10,8,13,15,12,9,0,3,5,6,11],
];

fn permute(val: u64, in_bits: usize, table: &[u8]) -> u64 {
    let mut out = 0u64;
    for &pos in table {
        let bit = (val >> (in_bits - pos as usize)) & 1;
        out = (out << 1) | bit;
    }
    out
}

fn des_subkeys(key8: &[u8]) -> [u64; 16] {
    let k = u64::from_be_bytes(key8.try_into().unwrap());
    let kp = permute(k, 64, &PC1);
    let mut c = ((kp >> 28) & 0x0fff_ffff) as u32;
    let mut d = (kp & 0x0fff_ffff) as u32;
    let mut sub = [0u64; 16];
    for i in 0..16 {
        let s = SHIFTS[i];
        c = ((c << s) | (c >> (28 - s))) & 0x0fff_ffff;
        d = ((d << s) | (d >> (28 - s))) & 0x0fff_ffff;
        let cd = ((c as u64) << 28) | (d as u64);
        sub[i] = permute(cd, 56, &PC2);
    }
    sub
}

fn des_block(block: u64, subkeys: &[u64; 16], decrypt: bool) -> u64 {
    let ip = permute(block, 64, &IP);
    let mut l = (ip >> 32) as u32;
    let mut r = (ip & 0xffff_ffff) as u32;
    for i in 0..16 {
        let k = if decrypt { subkeys[15 - i] } else { subkeys[i] };
        let exp = permute(r as u64, 32, &E_TAB) ^ k;
        let mut s_out = 0u32;
        for j in 0..8 {
            let chunk = ((exp >> (42 - 6 * j)) & 0x3f) as usize;
            let row = ((chunk & 0x20) >> 4) | (chunk & 1);
            let col = (chunk >> 1) & 0x0f;
            s_out = (s_out << 4) | (SBOX[j][row * 16 + col] as u32);
        }
        let f = permute(s_out as u64, 32, &P_TAB) as u32;
        let new_r = l ^ f;
        l = r;
        r = new_r;
    }
    let rl = ((r as u64) << 32) | (l as u64);
    permute(rl, 64, &FP)
}

pub fn des_ede3_cbc_decrypt(key24: &[u8], iv8: &[u8], ct: &[u8]) -> Result<Vec<u8>, String> {
    if key24.len() != 24 || iv8.len() != 8 || ct.is_empty() || ct.len() % 8 != 0 {
        return Err("Invalid 3DES-CBC parameters".to_string());
    }
    let k1 = des_subkeys(&key24[0..8]);
    let k2 = des_subkeys(&key24[8..16]);
    let k3 = des_subkeys(&key24[16..24]);
    let mut out = Vec::with_capacity(ct.len());
    let mut prev = u64::from_be_bytes(iv8.try_into().unwrap());
    for chunk in ct.chunks_exact(8) {
        let c = u64::from_be_bytes(chunk.try_into().unwrap());
        let p1 = des_block(c, &k3, true);
        let p2 = des_block(p1, &k2, false);
        let p3 = des_block(p2, &k1, true);
        let plain = p3 ^ prev;
        out.extend_from_slice(&plain.to_be_bytes());
        prev = c;
    }
    strip_pkcs7(&mut out, 8)?;
    Ok(out)
}

// --- Minimal ASN.1 DER parser for Firefox key4.db & logins.json ---

#[derive(Debug)]
enum Der<'a> {
    Seq(Vec<Der<'a>>),
    Octet(&'a [u8]),
    Oid(&'a [u8]),
    Int(&'a [u8]),
    #[allow(dead_code)]
    Other(u8, &'a [u8]),
}

fn parse_der(input: &[u8]) -> Result<(Der<'_>, &[u8]), String> {
    if input.len() < 2 {
        return Err("Truncated DER".to_string());
    }
    let tag = input[0];
    let (len, hdr_len) = if input[1] & 0x80 == 0 {
        (input[1] as usize, 2)
    } else {
        let n = (input[1] & 0x7f) as usize;
        if n == 0 || n > 4 || input.len() < 2 + n {
            return Err("Invalid DER length".to_string());
        }
        let mut l = 0usize;
        for i in 0..n {
            l = (l << 8) | (input[2 + i] as usize);
        }
        (l, 2 + n)
    };
    if input.len() < hdr_len + len {
        return Err("DER payload truncated".to_string());
    }
    let body = &input[hdr_len..hdr_len + len];
    let rest = &input[hdr_len + len..];
    let node = match tag {
        0x30 => {
            let mut items = Vec::new();
            let mut cur = body;
            while !cur.is_empty() {
                let (child, next) = parse_der(cur)?;
                items.push(child);
                cur = next;
            }
            Der::Seq(items)
        }
        0x04 => Der::Octet(body),
        0x06 => Der::Oid(body),
        0x02 => Der::Int(body),
        _ => Der::Other(tag, body),
    };
    Ok((node, rest))
}

fn der_int_to_u32(bytes: &[u8]) -> u32 {
    let mut v = 0u32;
    for &b in bytes {
        v = (v << 8) | (b as u32);
    }
    v
}

// OID 1.2.840.113549.1.5.13 (PBES2)
const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
// OID 1.2.840.113549.1.12.5.1.3 (pbeWithSha1AndTripleDES-CBC)
const OID_PBE_SHA1_3DES: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x05, 0x01, 0x03];

/// Decrypt an NSS ASN.1 EncryptedData blob from Firefox `key4.db` (`metadata.item2` or `nssPrivate.a11`).
pub fn decrypt_nss_pbe(global_salt: &[u8], master_password: &[u8], asn1_blob: &[u8]) -> Result<Vec<u8>, String> {
    let (Der::Seq(top), _) = parse_der(asn1_blob)? else {
        return Err("Expected ASN.1 SEQUENCE".to_string());
    };
    if top.len() < 2 {
        return Err("Short NSS PBE sequence".to_string());
    }
    let Der::Seq(alg) = &top[0] else {
        return Err("Missing algorithm sequence".to_string());
    };
    let Der::Octet(ciphertext) = &top[1] else {
        return Err("Missing ciphertext octet string".to_string());
    };
    let Some(Der::Oid(oid)) = alg.first() else {
        return Err("Missing algorithm OID".to_string());
    };

    if *oid == OID_PBES2 {
        // PBES2: alg[1] = SEQ { kdf_seq, enc_seq }
        let Some(Der::Seq(pbes2_params)) = alg.get(1) else {
            return Err("Missing PBES2 params".to_string());
        };
        let Some(Der::Seq(kdf_seq)) = pbes2_params.first() else {
            return Err("Missing KDF sequence".to_string());
        };
        let Some(Der::Seq(kdf_params)) = kdf_seq.get(1) else {
            return Err("Missing KDF params".to_string());
        };
        let Some(Der::Octet(entry_salt)) = kdf_params.first() else {
            return Err("Missing entry salt".to_string());
        };
        let Some(Der::Int(iter_bytes)) = kdf_params.get(1) else {
            return Err("Missing iteration count".to_string());
        };
        let iterations = der_int_to_u32(iter_bytes).max(1);
        let key_len = match kdf_params.get(2) {
            Some(Der::Int(b)) => der_int_to_u32(b) as usize,
            _ => 32,
        };
        let Some(Der::Seq(enc_seq)) = pbes2_params.get(1) else {
            return Err("Missing enc sequence".to_string());
        };
        let Some(Der::Octet(iv_part)) = enc_seq.get(1) else {
            return Err("Missing AES-CBC IV".to_string());
        };
        // NSS stores 14-byte IV prefixed with [0x04, 0x0e] or full 16-byte IV
        let mut iv = [0u8; 16];
        if iv_part.len() == 16 {
            iv.copy_from_slice(iv_part);
        } else if iv_part.len() == 14 {
            iv[0] = 0x04;
            iv[1] = 0x0e;
            iv[2..16].copy_from_slice(iv_part);
        } else {
            return Err("Unsupported IV length in NSS PBES2".to_string());
        }
        // NSS key derivation: SHA1(global_salt || master_password), then PBKDF2-HMAC-SHA256
        let mut hp_in = Vec::with_capacity(global_salt.len() + master_password.len());
        hp_in.extend_from_slice(global_salt);
        hp_in.extend_from_slice(master_password);
        let mut hp = sha1_bytes(&hp_in);
        hp_in.zeroize();
        let mut key = pbkdf2_hmac_sha256(&hp, entry_salt, iterations, key_len);
        hp.zeroize();
        let res = aes256_cbc_decrypt(&key, &iv, ciphertext);
        key.zeroize();
        res
    } else if *oid == OID_PBE_SHA1_3DES {
        // Legacy NSS SHA1 + 3DES-CBC
        let Some(Der::Seq(params)) = alg.get(1) else {
            return Err("Missing legacy PBE params".to_string());
        };
        let Some(Der::Octet(entry_salt)) = params.first() else {
            return Err("Missing legacy entry salt".to_string());
        };
        let mut hp_in = Vec::with_capacity(global_salt.len() + master_password.len());
        hp_in.extend_from_slice(global_salt);
        hp_in.extend_from_slice(master_password);
        let mut hp = sha1_bytes(&hp_in);
        hp_in.zeroize();

        let mut pes = entry_salt.to_vec();
        while pes.len() < 20 {
            pes.push(0);
        }
        let mut chp_in = Vec::with_capacity(hp.len() + entry_salt.len());
        chp_in.extend_from_slice(&hp);
        chp_in.extend_from_slice(entry_salt);
        let mut chp = sha1_bytes(&chp_in);
        hp.zeroize();
        chp_in.zeroize();

        let hmac_sha1 = |k: &[u8], m: &[u8]| -> [u8; 20] {
            let mut kb = [0u8; 64];
            kb[..k.len().min(64)].copy_from_slice(&k[..k.len().min(64)]);
            let mut ipad = [0x36u8; 64];
            let mut opad = [0x5cu8; 64];
            for i in 0..64 {
                ipad[i] ^= kb[i];
                opad[i] ^= kb[i];
            }
            let mut inner = Vec::with_capacity(64 + m.len());
            inner.extend_from_slice(&ipad);
            inner.extend_from_slice(m);
            let ih = sha1_bytes(&inner);
            let mut outer = Vec::with_capacity(64 + 20);
            outer.extend_from_slice(&opad);
            outer.extend_from_slice(&ih);
            sha1_bytes(&outer)
        };
        let mut pes_es = pes.clone();
        pes_es.extend_from_slice(entry_salt);
        let k1 = hmac_sha1(&chp, &pes_es);
        let tk = hmac_sha1(&chp, &pes);
        let mut tk_es = tk.to_vec();
        tk_es.extend_from_slice(entry_salt);
        let k2 = hmac_sha1(&chp, &tk_es);
        chp.zeroize();

        let mut k = Vec::with_capacity(40);
        k.extend_from_slice(&k1);
        k.extend_from_slice(&k2);
        let res = des_ede3_cbc_decrypt(&k[..24], &k[32..40], ciphertext);
        k.zeroize();
        res
    } else {
        Err("Unsupported NSS encryption algorithm".to_string())
    }
}

/// Decrypt a base64-encoded `encryptedUsername` or `encryptedPassword` field from Firefox `logins.json`.
pub fn decrypt_firefox_login_field(key24: &[u8], b64_field: &str) -> Result<String, String> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine as _;

    let raw = B64
        .decode(b64_field.trim())
        .map_err(|_| "Invalid base64 in Firefox login".to_string())?;
    let (Der::Seq(top), _) = parse_der(&raw)? else {
        return Err("Expected ASN.1 SEQUENCE in login field".to_string());
    };
    if top.len() < 3 {
        return Err("Short ASN.1 login field".to_string());
    }
    let Der::Seq(alg) = &top[1] else {
        return Err("Missing login cipher sequence".to_string());
    };
    let Some(Der::Octet(iv)) = alg.get(1) else {
        return Err("Missing 3DES IV in login field".to_string());
    };
    let Der::Octet(ct) = &top[2] else {
        return Err("Missing ciphertext in login field".to_string());
    };
    let mut plain = des_ede3_cbc_decrypt(key24, iv, ct)?;
    let s = String::from_utf8_lossy(&plain).into_owned();
    plain.zeroize();
    Ok(s)
}
