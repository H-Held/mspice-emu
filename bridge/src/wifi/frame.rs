// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! IEEE 802.11 frames on the simulated air (emu#025): the MAC header,
//! FCS and the management bodies of a 2.4 GHz network (beacon, probe,
//! open authentication, association, deauthentication), data frames with
//! LLC/SNAP and ACK. Real layouts, so lengths and airtimes are realistic.
//! No encryption: data frames carry plain text (simulation only).

pub const BROADCAST: [u8; 6] = [0xff; 6];

/// Frame types used here (type and subtype of the frame control field).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AssocReq,
    AssocResp,
    ProbeReq,
    ProbeResp,
    Beacon,
    Auth,
    Deauth,
    Data,
    Ack,
}

impl Kind {
    const fn fc0(self) -> u8 {
        match self {
            Self::AssocReq => 0x00,
            Self::AssocResp => 0x10,
            Self::ProbeReq => 0x40,
            Self::ProbeResp => 0x50,
            Self::Beacon => 0x80,
            Self::Auth => 0xb0,
            Self::Deauth => 0xc0,
            Self::Data => 0x08,
            Self::Ack => 0xd4,
        }
    }

    fn from_fc0(fc0: u8) -> Option<Self> {
        [
            Self::AssocReq,
            Self::AssocResp,
            Self::ProbeReq,
            Self::ProbeResp,
            Self::Beacon,
            Self::Auth,
            Self::Deauth,
            Self::Data,
            Self::Ack,
        ]
        .into_iter()
        .find(|kind| kind.fc0() == fc0)
    }
}

/// One frame. `addr2`, `addr3`, `seq` are unused for ACK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub to_ds: bool,
    pub from_ds: bool,
    pub retry: bool,
    /// Duration field in us: SIFS plus the expected ACK airtime (0: no ACK).
    pub duration: u16,
    pub addr1: [u8; 6],
    pub addr2: [u8; 6],
    pub addr3: [u8; 6],
    pub seq: u16,
    pub body: Vec<u8>,
}

impl Frame {
    pub fn new(kind: Kind, addr1: [u8; 6], addr2: [u8; 6], addr3: [u8; 6], body: Vec<u8>) -> Self {
        Self {
            kind,
            to_ds: false,
            from_ds: false,
            retry: false,
            duration: 0,
            addr1,
            addr2,
            addr3,
            seq: 0,
            body,
        }
    }

    pub fn ack(ra: [u8; 6]) -> Self {
        Self::new(Kind::Ack, ra, [0; 6], [0; 6], Vec::new())
    }

    /// Header, body and FCS (CRC-32).
    pub fn encode(&self) -> Vec<u8> {
        let mut flags = 0u8;
        if self.to_ds {
            flags |= 0x01;
        }
        if self.from_ds {
            flags |= 0x02;
        }
        if self.retry {
            flags |= 0x08;
        }
        let mut out = vec![self.kind.fc0(), flags];
        out.extend(self.duration.to_le_bytes());
        out.extend(self.addr1);
        if self.kind != Kind::Ack {
            out.extend(self.addr2);
            out.extend(self.addr3);
            out.extend((self.seq << 4).to_le_bytes());
            out.extend(&self.body);
        }
        let fcs = crc32(&out);
        out.extend(fcs.to_le_bytes());
        out
    }

    /// `None`: too short, bad FCS or a type not used here.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (data, fcs) = bytes.split_at_checked(bytes.len().checked_sub(4)?)?;
        if crc32(data).to_le_bytes() != *fcs {
            return None;
        }
        let kind = Kind::from_fc0(*data.first()?)?;
        let flags = *data.get(1)?;
        let mac = |at: usize| -> Option<[u8; 6]> { data.get(at..at + 6)?.try_into().ok() };
        let addr1 = mac(4)?;
        if kind == Kind::Ack {
            return (data.len() == 10).then(|| Self::ack(addr1));
        }
        let seq = u16::from_le_bytes([*data.get(22)?, *data.get(23)?]) >> 4;
        Some(Self {
            kind,
            to_ds: flags & 0x01 != 0,
            from_ds: flags & 0x02 != 0,
            retry: flags & 0x08 != 0,
            duration: u16::from_le_bytes([*data.get(2)?, *data.get(3)?]),
            addr1,
            addr2: mac(10)?,
            addr3: mac(16)?,
            seq,
            body: data.get(24..)?.to_vec(),
        })
    }
}

/// CRC-32 (IEEE 802.3), bitwise.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

// ------------------------------------------------------------ bodies

const IE_SSID: u8 = 0;
const IE_RATES: u8 = 1;
const IE_DS: u8 = 3;
const IE_RSN: u8 = 48;
/// 1, 2, 5.5, 11 Mbit/s basic; 6, 9, 12, 18 Mbit/s.
const RATES: [u8; 8] = [0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24];
/// RSN: version 1, group CCMP, one pairwise CCMP, one AKM PSK, no caps.
const RSN_PSK: [u8; 18] = [
    1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2,
];
/// Capability: ESS, short slot; privacy for WPA2.
const CAP_ESS: u16 = 0x0401;
const CAP_PRIVACY: u16 = 0x0010;

fn ie(out: &mut Vec<u8>, id: u8, data: &[u8]) {
    let n = data.len().min(255);
    out.extend([id, n as u8]);
    out.extend(&data[..n]);
}

/// Information elements of a body from `start`: (id, data).
fn elements(body: &[u8], start: usize) -> Vec<(u8, &[u8])> {
    let mut list = Vec::new();
    let mut at = start;
    while let (Some(&id), Some(&len)) = (body.get(at), body.get(at + 1)) {
        let Some(data) = body.get(at + 2..at + 2 + usize::from(len)) else {
            break;
        };
        list.push((id, data));
        at += 2 + usize::from(len);
    }
    list
}

/// What a beacon or probe response says about a network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bss {
    pub ssid: Vec<u8>,
    pub channel: u8,
    pub wpa2: bool,
}

/// Beacon or probe response body. `hidden`: empty SSID element (beacons
/// of a hidden network).
pub fn bss_body(bss: &Bss, tsf_us: u64, hidden: bool) -> Vec<u8> {
    let mut out = tsf_us.to_le_bytes().to_vec();
    out.extend(100u16.to_le_bytes());
    let cap = if bss.wpa2 {
        CAP_ESS | CAP_PRIVACY
    } else {
        CAP_ESS
    };
    out.extend(cap.to_le_bytes());
    ie(&mut out, IE_SSID, if hidden { &[] } else { &bss.ssid });
    ie(&mut out, IE_RATES, &RATES);
    ie(&mut out, IE_DS, &[bss.channel]);
    if bss.wpa2 {
        ie(&mut out, IE_RSN, &RSN_PSK);
    }
    out
}

pub fn parse_bss(body: &[u8]) -> Option<Bss> {
    let cap = u16::from_le_bytes([*body.get(10)?, *body.get(11)?]);
    let mut bss = Bss {
        ssid: Vec::new(),
        channel: 0,
        wpa2: cap & CAP_PRIVACY != 0,
    };
    for (id, data) in elements(body, 12) {
        match id {
            IE_SSID => bss.ssid = data.to_vec(),
            IE_DS => bss.channel = *data.first()?,
            IE_RSN => bss.wpa2 = true,
            _ => {}
        }
    }
    Some(bss)
}

/// Probe request: SSID (empty: any) and rates.
pub fn probe_req_body(ssid: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    ie(&mut out, IE_SSID, ssid);
    ie(&mut out, IE_RATES, &RATES);
    out
}

pub fn parse_probe_req(body: &[u8]) -> Vec<u8> {
    elements(body, 0)
        .into_iter()
        .find(|(id, _)| *id == IE_SSID)
        .map(|(_, data)| data.to_vec())
        .unwrap_or_default()
}

/// Open system authentication: (sequence, status).
pub fn auth_body(seq: u16, status: u16) -> Vec<u8> {
    let mut out = 0u16.to_le_bytes().to_vec();
    out.extend(seq.to_le_bytes());
    out.extend(status.to_le_bytes());
    out
}

pub fn parse_auth(body: &[u8]) -> Option<(u16, u16)> {
    let word = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
    (word(0)? == 0).then_some(())?;
    Some((word(2)?, word(4)?))
}

pub fn assoc_req_body(ssid: &[u8], wpa2: bool) -> Vec<u8> {
    let cap = if wpa2 { CAP_ESS | CAP_PRIVACY } else { CAP_ESS };
    let mut out = cap.to_le_bytes().to_vec();
    out.extend(10u16.to_le_bytes());
    ie(&mut out, IE_SSID, ssid);
    ie(&mut out, IE_RATES, &RATES);
    if wpa2 {
        ie(&mut out, IE_RSN, &RSN_PSK);
    }
    out
}

/// (SSID, RSN element present).
pub fn parse_assoc_req(body: &[u8]) -> Option<(Vec<u8>, bool)> {
    body.get(3)?;
    let mut ssid = Vec::new();
    let mut rsn = false;
    for (id, data) in elements(body, 4) {
        match id {
            IE_SSID => ssid = data.to_vec(),
            IE_RSN => rsn = true,
            _ => {}
        }
    }
    Some((ssid, rsn))
}

pub fn assoc_resp_body(status: u16, aid: u16) -> Vec<u8> {
    let mut out = CAP_ESS.to_le_bytes().to_vec();
    out.extend(status.to_le_bytes());
    out.extend((aid | 0xc000).to_le_bytes());
    ie(&mut out, IE_RATES, &RATES);
    out
}

/// (status, AID).
pub fn parse_assoc_resp(body: &[u8]) -> Option<(u16, u16)> {
    let word = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
    Some((word(2)?, word(4)? & 0x3fff))
}

pub fn reason_body(reason: u16) -> Vec<u8> {
    reason.to_le_bytes().to_vec()
}

pub fn parse_reason(body: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes([*body.first()?, *body.get(1)?]))
}

const SNAP: [u8; 6] = [0xaa, 0xaa, 0x03, 0, 0, 0];

/// Data body: LLC/SNAP header with `ethertype`, then `payload`.
pub fn data_body(ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = SNAP.to_vec();
    out.extend(ethertype.to_be_bytes());
    out.extend(payload);
    out
}

/// (ethertype, payload) of a data body.
pub fn parse_data(body: &[u8]) -> Option<(u16, &[u8])> {
    if body.get(..6)? != SNAP {
        return None;
    }
    Some((
        u16::from_be_bytes([*body.get(6)?, *body.get(7)?]),
        body.get(8..)?,
    ))
}

// ------------------------------------------------------ 4-way handshake

pub const ETHERTYPE_EAPOL: u16 = 0x888e;

/// EAPOL-Key message `number` (1 to 4) with `nonce` and `mic`: the real
/// 99-byte layout (no key data). The MIC is no real HMAC: see [`mic`].
pub fn eapol_key(number: u8, nonce: &[u8; 32], mic: &[u8; 16]) -> Vec<u8> {
    let mut out = vec![2, 3, 0, 95, 2];
    // Key information: version 2, pairwise; the message number in the
    // low bits of the reserved upper byte (simulation only).
    out.extend([number, 0x8a]);
    out.extend(16u16.to_be_bytes());
    out.extend(u64::from(number).to_be_bytes());
    out.extend(nonce);
    out.extend([0u8; 16 + 8 + 8]);
    out.extend(mic);
    out.extend(0u16.to_be_bytes());
    out
}

/// (number, nonce, mic) of an EAPOL-Key message.
pub fn parse_eapol_key(payload: &[u8]) -> Option<(u8, [u8; 32], [u8; 16])> {
    if payload.len() != 99 || payload.get(1) != Some(&3) {
        return None;
    }
    let number = *payload.get(5)?;
    let nonce = payload.get(17..49)?.try_into().ok()?;
    let mic = payload.get(81..97)?.try_into().ok()?;
    Some((number, nonce, mic))
}

/// Message check of the simulated handshake: FNV-1a over SSID,
/// passphrase, both nonces and the message number. Not cryptographic; it
/// only lets the access point tell a wrong passphrase.
pub fn mic(
    ssid: &[u8],
    passphrase: &[u8],
    anonce: &[u8; 32],
    snonce: &[u8; 32],
    number: u8,
) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (half, seed) in [0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4]
        .into_iter()
        .enumerate()
    {
        let mut hash = seed;
        for part in [
            ssid,
            &[0xff],
            passphrase,
            &[0xff],
            anonce,
            snonce,
            &[number],
        ] {
            for &byte in part {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
        out[half * 8..half * 8 + 8].copy_from_slice(&hash.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_of_known_text() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn frames_round_trip_and_bad_fcs_is_none() {
        let mut frame = Frame::new(
            Kind::Data,
            [2, 0, 0, 0, 0, 1],
            [1, 2, 3, 4, 5, 6],
            BROADCAST,
            data_body(0x0800, b"hello"),
        );
        frame.to_ds = true;
        frame.retry = true;
        frame.seq = 4095;
        frame.duration = 44;
        let bytes = frame.encode();
        assert_eq!(bytes.len(), 24 + 8 + 5 + 4);
        assert_eq!(Frame::decode(&bytes), Some(frame));
        let ack = Frame::ack([1; 6]);
        assert_eq!(ack.encode().len(), 14);
        assert_eq!(Frame::decode(&ack.encode()), Some(ack));
        // Negative: one bit flipped, too short, unknown type.
        let mut broken = bytes.clone();
        broken[30] ^= 1;
        assert_eq!(Frame::decode(&broken), None);
        assert_eq!(Frame::decode(&bytes[..3]), None);
        let mut other = vec![0x84u8; 20];
        let fcs = crc32(&other);
        other.extend(fcs.to_le_bytes());
        assert_eq!(Frame::decode(&other), None);
    }

    #[test]
    fn bodies_round_trip() {
        let bss = Bss {
            ssid: b"home".to_vec(),
            channel: 6,
            wpa2: true,
        };
        assert_eq!(parse_bss(&bss_body(&bss, 5, false)), Some(bss.clone()));
        let hidden = parse_bss(&bss_body(&bss, 5, true)).unwrap();
        assert!(hidden.ssid.is_empty() && hidden.channel == 6);
        assert_eq!(parse_probe_req(&probe_req_body(b"x")), b"x");
        assert_eq!(parse_auth(&auth_body(2, 0)), Some((2, 0)));
        assert_eq!(
            parse_assoc_req(&assoc_req_body(b"home", true)),
            Some((b"home".to_vec(), true))
        );
        assert_eq!(parse_assoc_resp(&assoc_resp_body(0, 3)), Some((0, 3)));
        assert_eq!(parse_reason(&reason_body(15)), Some(15));
        assert_eq!(
            parse_data(&data_body(0x0806, b"ab")),
            Some((0x0806, &b"ab"[..]))
        );
        let key = eapol_key(2, &[7; 32], &[9; 16]);
        assert_eq!(key.len(), 99);
        assert_eq!(parse_eapol_key(&key), Some((2, [7; 32], [9; 16])));
        // Negative: wrong passphrase gives another MIC.
        let a = mic(b"home", b"right123", &[1; 32], &[2; 32], 2);
        assert_ne!(a, mic(b"home", b"wrong123", &[1; 32], &[2; 32], 2));
        assert_eq!(a, mic(b"home", b"right123", &[1; 32], &[2; 32], 2));
    }
}
